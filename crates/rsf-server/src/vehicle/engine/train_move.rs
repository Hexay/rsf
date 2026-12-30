//! A lone train engine on its track without a solver: `TrainCar.FrontTrainCarTick`'s move along the spline and
//! `CompleteTrain.ApplyCollisionsToTrackSpeed` over its two `TriggerTrainCollisions`.
//! TODO(exact): coupled cars, other trains and bodies in the triggers (`HandleTrainCollision`,
//! `HandleRigidbodyCollision`), the collision damage and its effect, `ITrainCollidable` (barricades),
//! the "Railway" tag (such an object is no static content).

use bevy_ecs::prelude::*;
use rsf_physics::{Obb, QueryFilter, Volume, v3};
use rsf_vehicle::Vehicle;
use rsf_vehicle::complete_train::OnTrack;
use rsf_vehicle::train_collide::{EndState, StaticCollision, handle_static_collisions};

use super::Engine;
use super::train_car::{self, BogieYaws};
use super::train_signal::TrackUser;
use super::train_track::{self, Request};
use crate::entity::bounds::{StoredRotation, world_frame};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item_physics::net_position;
use crate::math::unity as u;
use crate::physics::Physics;
use crate::truth::trains::TrainTracks;

/// Whether our server moves the car: it stands on a track, its body's mass is known (`forces / mass`) and no
/// recorded pose or speed drives it.
pub fn simulated(world: &World, e: Entity) -> bool {
    world.get::<TrackUser>(e).is_some()
        && world.get::<Engine>(e).is_some_and(|en| en.0.train.mass > 0.0)
        && world.contains_resource::<TrainTracks>()
        && world.get::<crate::vehicle::track::Track>(e).is_none()
        && crate::vehicle::track_pins::pinned_speed(world, e).is_none()
        && super::dump::pinned_depth(world, e).is_none()
}

/// `BaseVehicle.DetermineIfStationary` of a car we move: its body asleep and nobody mounted.
pub fn stationary(world: &World, e: Entity) -> Option<bool> {
    let en = world.get::<Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::Train)?;
    let asleep = en.0.train.ct.asleep;
    simulated(world, e).then(|| asleep && !crate::vehicle::base_vehicle::any_mounted(world, e))
}

/// `Spawn`'s side of the model.
pub fn put(world: &mut World, e: Entity, track: OnTrack) {
    if let Some(mut en) = world.get_mut::<Engine>(e) {
        en.0.train.ct.track = track;
    }
}

/// `staticContents` of one end after the last physics step: what stands in its box and hangs on no rigidbody,
/// by owner (0 the map). An entity counts only on the end's own side of the box (`OnObjectAdded`).
fn static_contents(world: &World, e: Entity, front: bool) -> Vec<u64> {
    let Some(prefab) = crate::vehicle::prefab(world, e) else { return Vec::new() };
    let (pos, rot) = world_frame(world, e);
    let forward = u::rotate(rot, v3(0.0, 0.0, 1.0));
    let phys = world.resource::<Physics>();
    let mut out = Vec::new();
    for t in prefab.components.train_ends.iter().filter(|t| t.front == front) {
        let center = pos + rot.rotate(t.center);
        let volume = Volume::Box(Obb { center, rotation: rot.mul_native(t.rotation), half: t.size * 0.5 });
        let mut refs = Vec::new();
        phys.world.trigger_overlap(&volume, &QueryFilter::mask(t.interest_layers), &mut refs);
        for owner in refs.into_iter().filter_map(|r| phys.world.describe(r)).map(|(_, owner)| owner) {
            if (owner == 0 || holds(world, e, owner, forward, center, front)) && !out.contains(&owner) {
                out.push(owner);
            }
        }
    }
    out
}

fn holds(world: &World, car: Entity, owner: u64, forward: rsf_physics::Vec3, center: rsf_physics::Vec3, front: bool) -> bool {
    let Some(&o) = world.resource::<NetIndex>().0.get(&NetId(owner)) else { return false };
    let root = crate::vehicle::ballista::pose::root_parent(world, o);
    let body = |x: Entity| crate::vehicle::prefab(world, x).is_some_and(|p| !p.components.rigidbodies.is_empty());
    if root == car || body(o) || body(root) {
        return false;
    }
    crate::entity::bounds::world_bounds(world, o).is_none_or(|b| (u::dot_v(forward, b.position - center) > 0.0) == front)
}

/// port: CompleteTrain.HasAnyCollisions
#[crate::probe::hit]
pub fn has_any_collisions(world: &World, e: Entity) -> bool {
    let stepped = world.get::<Engine>(e).is_some_and(|en| en.0.train.ct.track.stepped);
    stepped && [true, false].into_iter().any(|front| !static_contents(world, e, front).is_empty())
}

/// port: CompleteTrain.ApplyCollisionsToTrackSpeed(Single,Single,Single) — both ends' static collisions.
#[crate::probe::hit]
pub fn apply_collisions_to_track_speed(world: &World, e: Entity, v: &mut Vehicle, mut speed: f32) -> f32 {
    let track = &mut v.train.ct.track;
    for front in [true, false] {
        let contents = if track.stepped { static_contents(world, e, front) } else { Vec::new() };
        let (end, at_end): (&mut EndState, bool) = if front { (&mut track.front, track.front_at_end) } else { (&mut track.rear, track.rear_at_end) };
        let was = end.state;
        let index = &world.resource::<NetIndex>().0;
        let mut alive = |o: u64| o == 0 || index.contains_key(&NetId(o));
        speed = handle_static_collisions(&mut alive, at_end || !contents.is_empty(), front, speed, end, Some(&contents));
        if end.state != was && end.state == StaticCollision::StaticColliding {
            let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
            tracing::debug!(target: "rsf_server::vehicle::train", "train car {id}: front {front} against {contents:?}, end of line {at_end}");
        }
    }
    track.stepped = true;
    speed
}

/// port: TrainCar.FrontTrainCarTick
/// port: TrainCar.MoveFrontWheelsAlongTrackSpline
#[crate::probe::hit]
pub fn front_train_car_tick(world: &mut World, e: Entity, v: &mut Vehicle, selection: i32, dt: f32) {
    let Some(front) = world.get::<TrackUser>(e).copied() else { return };
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(tracks) = world.get_resource::<TrainTracks>() else { return };
    let Some(car) = tracks.cars.get(&prefab).copied() else { return };
    let (_, rot) = world_frame(world, e);
    let forward = u::rotate(rot, v3(0.0, 0.0, 1.0));
    let track = &mut v.train.ct.track;
    let req = Request { selection, alt_a: track.rear_section.filter(|&r| r != front.spline), alt_b: None };
    let moved = train_track::move_along(tracks, front.spline, front.dist, forward, v.train.ct.track_speed * dt, req);
    track.front_at_end = moved.at_end_of_line;
    let req = Request { selection, alt_a: None, alt_b: Some(front.spline) };
    let set = train_car::the_rest_from_front_wheel(tracks, &car, TrackUser { spline: moved.spline, dist: moved.dist }, forward, req, track);
    if world.get::<net_position::PositionTick>(e).is_none() {
        let tick = crate::vehicle::prefab(world, e).and_then(|i| i.position_tick);
        let (rate, fixed) = tick.unwrap_or((net_position::RATE, false));
        net_position::start_with(world, e, rate, fixed);
    }
    let before = world_frame(world, e);
    crate::entity::root_pose::write(world, e, set.position, set.rotation);
    if world_frame(world, e) != before {
        v.train.ct.still = 0;
    }
    net_position::mark_changed(world, e);
    let q = world.get::<StoredRotation>(e).map_or(set.rotation, |r| r.q);
    let spawned = world.get::<BogieYaws>(e).map_or(0.0, |y| y.spawned);
    world.entity_mut(e).insert((set.yaws(q, spawned), set.front));
}
