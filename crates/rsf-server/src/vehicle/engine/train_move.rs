//! A train car on its track without a solver: `TrainCar.MoveFrontWheelsAlongTrackSpline` and what its two
//! `TriggerTrainCollisions` hold.
//! TODO(exact): the "Railway" tag (such an object is no static content).

use bevy_ecs::prelude::*;
use rsf_physics::{Aabb, Obb, QueryFilter, Volume, v3};

use super::train_car::{self, BogieYaws};
use super::train_sets::{self, car_mut};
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
    train_sets::car(world, e).is_some()
        && world.get::<crate::vehicle::track::Track>(e).is_none()
        && crate::vehicle::track_pins::pinned_speed(world, e).is_none()
        && super::dump::pinned_depth(world, e).is_none()
}

/// `BaseVehicle.DetermineIfStationary` of a car we move: its body asleep and nobody mounted.
pub fn stationary(world: &World, e: Entity) -> Option<bool> {
    simulated(world, e).then(|| super::train_tick::asleep(world, e) && !crate::vehicle::base_vehicle::any_mounted(world, e))
}

/// A `TriggerTrainCollisions`' contents: `staticContents` by owner (0 the map), `trainContents`, `otherRigidbodyContents` by net id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contents {
    pub statics: Vec<u64>,
    pub trains: Vec<Entity>,
    pub bodies: Vec<u64>,
    /// Barricades in it that were never static (`CustomCollision` was true).
    pub through: Vec<u64>,
    /// The bounds of `colliderContents`' first.
    pub first: Option<Aabb>,
}

impl Contents {
    /// `HasAnyContents`
    pub fn any(&self) -> bool {
        !self.bodies.is_empty() || !self.statics.is_empty() || !self.trains.is_empty()
    }
}

/// The car's pose bits and the stamp of what stands around the trigger.
pub type ContentsKey = ([u32; 7], (u64, u64));

pub fn contents_key(world: &World, e: Entity, front: bool) -> ContentsKey {
    let (p, q) = world_frame(world, e);
    let pose = [p.x, p.y, p.z, q.x, q.y, q.z, q.w].map(f32::to_bits);
    let phys = &world.resource::<Physics>().world;
    let end = crate::vehicle::prefab(world, e).and_then(|i| i.components.train_ends.iter().find(|t| t.front == front));
    (pose, end.map_or((0, 0), |t| phys.region_stamp(&Volume::Box(end_box(t, p, q)))))
}

fn end_box(t: &crate::truth::train_ends::TrainEnd, pos: rsf_physics::Vec3, rot: rsf_physics::Quat) -> Obb {
    Obb { center: pos + rot.rotate(t.center), rotation: rot.mul_native(t.rotation), half: t.size * 0.5 }
}

/// The `triggerCollider` at one end, in the world.
pub fn end_boxes(world: &World, e: Entity, front: bool) -> impl Iterator<Item = Obb> {
    let (pos, rot) = world_frame(world, e);
    let ends = crate::vehicle::prefab(world, e).map_or(&[][..], |i| &i.components.train_ends);
    ends.iter().filter(move |t| t.front == front).map(move |t| end_box(t, pos, rot))
}

/// One end of a car after the last physics step. An entity counts only on the end's own side of the box (`OnObjectAdded`).
pub fn contents(world: &World, e: Entity, front: bool) -> Contents {
    let mut out = Contents::default();
    let Some(prefab) = crate::vehicle::prefab(world, e) else { return out };
    let (pos, rot) = world_frame(world, e);
    let forward = u::rotate(rot, v3(0.0, 0.0, 1.0));
    let phys = world.resource::<Physics>();
    for t in prefab.components.train_ends.iter().filter(|t| t.front == front) {
        let center = pos + rot.rotate(t.center);
        let volume = Volume::Box(end_box(t, pos, rot));
        let mut refs = Vec::new();
        phys.world.trigger_overlap(&volume, &QueryFilter::mask(t.interest_layers), &mut refs);
        for r in refs {
            let Some((_, owner)) = phys.world.describe(r) else { continue };
            if sort_in(world, e, owner, (forward, center, front), &mut out) && out.first.is_none() {
                out.first = phys.world.dynamic_bounds(r);
            }
        }
    }
    out
}

/// Whether the collider is in `colliderContents`. A barricade counts as static here; `train_couple::enter` asks it.
fn sort_in(world: &World, car: Entity, owner: u64, (forward, center, front): (rsf_physics::Vec3, rsf_physics::Vec3, bool), out: &mut Contents) -> bool {
    if out.statics.contains(&owner) {
        return true;
    }
    if owner == 0 {
        out.statics.push(owner);
        return true;
    }
    let Some(&o) = world.resource::<NetIndex>().0.get(&NetId(owner)) else { return false };
    let root = crate::vehicle::ballista::pose::root_parent(world, o);
    if root == car || !crate::entity::bounds::world_bounds(world, o).is_none_or(|b| (u::dot_v(forward, b.position - center) > 0.0) == front) {
        return false;
    }
    let body = |x: Entity| crate::vehicle::prefab(world, x).is_some_and(|p| !p.components.rigidbodies.is_empty());
    if train_sets::car(world, root).is_some() {
        if !out.trains.contains(&root) {
            out.trains.push(root);
        }
    } else if body(o) || body(root) {
        let id = crate::deployable::ctx::net_id(world, if body(o) { o } else { root });
        if !out.bodies.contains(&id) {
            out.bodies.push(id);
        }
    } else {
        out.statics.push(owner);
    }
    true
}

/// `MoveFrontWheelsAlongTrackSpline`'s arguments: from where, how far, `preferredAltTrack`, the driver's choice.
pub struct Move {
    pub from: TrackUser,
    pub dist: f32,
    pub alt: Option<usize>,
    pub selection: i32,
}

/// port: TrainCar.MoveFrontWheelsAlongTrackSpline
#[crate::probe::hit]
pub fn move_front_wheels(world: &mut World, e: Entity, m: Move) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(mut track) = train_sets::car(world, e).map(|c| c.track.clone()) else { return };
    let Some(tracks) = world.get_resource::<TrainTracks>() else { return };
    let Some(def) = tracks.cars.get(&prefab).copied() else { return };
    let before = world_frame(world, e);
    let forward = u::rotate(before.1, v3(0.0, 0.0, 1.0));
    let req = Request { selection: m.selection, alt_a: m.alt, alt_b: None };
    let moved = train_track::move_along(tracks, m.from.spline, m.from.dist, forward, m.dist, req);
    track.front_at_end = moved.at_end_of_line;
    let req = Request { selection: m.selection, alt_a: None, alt_b: Some(m.from.spline) };
    let set = train_car::the_rest_from_front_wheel(tracks, &def, TrackUser { spline: moved.spline, dist: moved.dist }, forward, req, &mut track);
    if world.get::<net_position::PositionTick>(e).is_none() {
        let tick = crate::vehicle::prefab(world, e).and_then(|i| i.position_tick);
        let (rate, fixed) = tick.unwrap_or((net_position::RATE, false));
        net_position::start_with(world, e, rate, fixed);
    }
    crate::entity::root_pose::write(world, e, set.position, set.rotation);
    let moved = world_frame(world, e) != before;
    if let Some(c) = car_mut(world, e) {
        c.track = track;
        if moved {
            c.still = 0;
        }
    }
    net_position::mark_changed(world, e);
    let q = world.get::<StoredRotation>(e).map_or(set.rotation, |r| r.q);
    let spawned = world.get::<BogieYaws>(e).map_or(0.0, |y| y.spawned);
    world.entity_mut(e).insert((set.yaws(q, spawned), set.front));
}
