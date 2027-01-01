//! `TrainCar`'s spawn-time side: `ServerInit`'s invokes (`DecayTick` is
//! `train_decay`), `Spawn`'s snap onto the track (`train_track`) and the
//! spawned car's `baseTrain` save.

use bevy_ecs::prelude::*;

use rsf_physics::v3;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::BaseTrain;

use super::train_signal::TrackUser;
use super::train_track::{self, Request};
use crate::entity::bounds::StoredRotation;
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::Networkable;
use crate::math::unity as u;
use crate::truth::trains::{CarDef, TrainTracks};
use rsf_vehicle::complete_train::OnTrack;

pub const UPDATE_CLIENTS: &str = "TrainCar.UpdateClients";
pub const DECAY_TICK: &str = "TrainCar.DecayTick";

/// `TrainCar.frontBogieYRot` / `rearBogieYRot` and `initialSpawnTime` as `Spawn` left them.
#[derive(Component, Debug, Clone, Copy)]
pub struct BogieYaws {
    pub front: f32,
    pub rear: f32,
    pub spawned: f32,
}

/// port: TrainCar.get_RecentlySpawned —`Time.time < initialSpawnTime + 2`. Without the stamp (a car with no track,
/// killed at once, or one a vector built) it is not.
#[crate::probe::hit]
pub fn recently_spawned(world: &World, e: Entity) -> bool {
    world.get::<BogieYaws>(e).is_some_and(|y| crate::determinism::start::time(world) < y.spawned + 2.0)
}

/// port: TrainCar.ServerInit — `InvokeRandomized(UpdateClients, 0, 0.15, 0.02)` and
/// `InvokeRandomized(DecayTick, Random.Range(20, 40), decayTickSpacing, decayTickSpacing × 0.1)`
/// (60 s on every train prefab: truth trains `decayTickSpacing`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let prefab = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    if !prefab.and_then(|p| world.resource::<crate::truth::Prefabs>().get(p)).is_some_and(|i| i.is("TrainCar")) {
        return;
    }
    invoke_randomized(world, e, UPDATE_CLIENTS, 0.0, 0.15, 0.02);
    let first = crate::rand::unpinned_range(world, "TrainCar.ServerInit", 20.0, 40.0);
    invoke_randomized(world, e, DECAY_TICK, first, DECAY_TICK_SPACING, DECAY_TICK_SPACING * 0.1);
    // a record's children spawn on their own, not under its Spawn
    if world.contains_resource::<crate::stability::LoadingSave>() {
        place(world, e);
    }
    // a wagon without template children never comes to `spawned::link`
    let info = prefab.and_then(|p| world.resource::<crate::truth::Prefabs>().get(p)).cloned();
    let save = info.and_then(|i| base_train(world, e, &i, &[]));
    if let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(e)
        && r.0.base_train.is_none()
    {
        r.0.base_train = save.map(Box::new);
    }
}

/// port: TrainCar.UpdateClients
#[crate::probe::hit]
pub fn update_clients(world: &mut World, e: Entity) {
    if !crate::vehicle::base_vehicle::is_moving(world, e) {
        return;
    }
    let (front, rear) = world.get::<BogieYaws>(e).map_or((0.0, 0.0), |y| (y.front, y.rear));
    let args = [crate::clocks::fixed::fixed_time(world), front, rear].iter().flat_map(|v| v.to_le_bytes()).collect();
    let id = world.resource::<crate::truth::StringPool>().get("BaseTrainUpdate");
    crate::entity::rpc::rpc_to_group(world, e, id, args);
}

/// [`spawn`] and its entry in the train registry; not a train car: nothing.
pub fn place(world: &mut World, e: Entity) {
    let Some(track) = spawn(world, e) else { return };
    super::train_sets::register(world, e, track);
    let yaws = world.get::<BogieYaws>(e).copied();
    // a record's own yaws win: vanilla's Load follows its Spawn
    if !world.contains_resource::<crate::stability::LoadingSave>()
        && let Some(y) = yaws
        && let Some(b) = world.get_mut::<crate::entity::saved::Restored>(e).and_then(|r| r.into_inner().0.base_train.as_deref_mut())
    {
        (b.front_bogie_y_rot, b.rear_bogie_y_rot) = (y.front, y.rear);
    }
}

/// port: TrainCar.Spawn (instant move) — after `base.Spawn()`, its children and its first snapshot: onto the track nearest
/// the front bogie (15 m): the front wheel at its spline point, the rear `distFrontToBackWheel`
/// back along the track (ServerInit's, from the spawn pose); a rear at the end of the line walks
/// the front back up from it. The car sits between them; the bogie yaws are the wheel tangents'
/// signed angles; a fresh car without room is killed (`space_is_clear`), as is any car with no
/// track within 15 m. `FrontTrackSection` registers it as a track user (`TrackUser`).
#[crate::probe::hit]
fn spawn(world: &mut World, e: Entity) -> Option<OnTrack> {
    let tracks = world.get_resource::<TrainTracks>()?;
    let car = world.get::<Networkable>(e).and_then(|n| tracks.cars.get(&n.prefab_id)).copied()?;
    let (pos, rot) = crate::entity::bounds::world_frame(world, e);
    let front = pos + u::rotate(rot, car.front_bogie);
    let rear = pos + u::rotate(rot, car.rear_bogie);
    let front_to_back = u::magnitude(front - rear);
    let Some((s, at)) = train_track::find_track_near(tracks, front, 15.0) else {
        // `killofftracktrains` (default true), loading or not.
        crate::entity::invoke_lockstep::invoke(world, e, crate::entity::invoke::Invoke::KillMessage, 0.0);
        return None;
    };
    let forward = u::rotate(rot, v3(0.0, 0.0, 1.0));
    let mut track = OnTrack { front_to_back, ..Default::default() };
    let set = the_rest_from_front_wheel(tracks, &car, TrackUser { spline: s, dist: at }, forward, Request::default(), &mut track);
    let stored = StoredRotation::new(set.rotation).q;
    let yaws = set.yaws(stored, crate::determinism::start::time(world));
    let (position, b) = (set.position, |v: f32| v.to_bits());
    tracing::debug!(target: "rsf_server::vehicle::train", "train car spawn on spline {s} at {at} (rear end {}): {:08x},{:08x},{:08x} yaws {:08x},{:08x}", track.rear_at_end, b(position.x), b(position.y), b(position.z), b(yaws.front), b(yaws.rear));
    for spawned in crate::entity::root_pose::under(world, e).into_iter().chain([e]) {
        crate::determinism::spawnlog::spawn_returned(world, spawned);
    }
    if crate::entity::root_pose::write(world, e, position, stored) {
        crate::item_physics::net_position::mark_changed(world, e);
    }
    world.entity_mut(e).insert((yaws, set.front));
    if !world.contains_resource::<crate::stability::LoadingSave>() && !space_is_clear(world, e) {
        crate::entity::invoke_lockstep::invoke(world, e, crate::entity::invoke::Invoke::KillMessage, 0.0);
    }
    Some(track)
}

/// What `SetTheRestFromFrontWheelData` writes: the pose, the front section and the wheels' tangents.
pub struct Placed {
    pub position: rsf_physics::Vec3,
    pub rotation: rsf_physics::Quat,
    pub front: TrackUser,
    tangents: [rsf_physics::Vec3; 2],
}

impl Placed {
    /// The bogie yaws under `q`, the rotation the transform took.
    pub fn yaws(&self, q: rsf_physics::Quat, spawned: f32) -> BogieYaws {
        let (fwd, up) = (u::rotate(q, v3(0.0, 0.0, 1.0)), u::rotate(q, v3(0.0, 1.0, 0.0)));
        BogieYaws { front: u::signed_angle_v(fwd, self.tangents[0], up), rear: u::signed_angle_v(fwd, self.tangents[1], up), spawned }
    }
}

/// port: TrainCar.SetTheRestFromFrontWheelData — `req.alt_b` is `additionalAlt`; `alt_a` is taken from the rear section.
#[crate::probe::hit]
pub fn the_rest_from_front_wheel(tracks: &TrainTracks, car: &CarDef, mut front: TrackUser, forward: rsf_physics::Vec3, req: Request, track: &mut OnTrack) -> Placed {
    let (mut front_at, mut front_tan) = train_track::position_and_tangent(tracks, front.spline, front.dist, forward);
    let back = train_track::move_along(tracks, front.spline, front.dist, forward, -track.front_to_back, Request { alt_a: track.rear_section, ..req });
    track.rear_at_end = back.at_end_of_line;
    let (rear_at, rear_tan) = train_track::position_and_tangent(tracks, back.spline, back.dist, forward);
    if back.at_end_of_line {
        let up = train_track::move_along(tracks, back.spline, back.dist, forward, track.front_to_back, Request { alt_a: Some(back.spline), ..req });
        track.front_at_end = up.at_end_of_line;
        front = TrackUser { spline: up.spline, dist: up.dist };
        (front_at, front_tan) = train_track::position_and_tangent(tracks, up.spline, up.dist, forward);
    }
    track.rear_section = Some(back.spline);
    let dir = u::normalized_v(front_at - rear_at);
    let look = u::look_rotation(dir, v3(0.0, 1.0, 0.0));
    let rotation = if u::magnitude(dir) == 0.0 { rsf_physics::Quat::IDENTITY } else { look };
    Placed { position: front_at - u::rotate(look, car.front_bogie), rotation, front, tangents: [front_tan, rear_tan] }
}

/// port: TrainCar.SpaceIsClear —no `Vehicle World` collider in the car's `WorldSpaceBounds` but
/// its own or its children's (`ColliderIsPartOfTrain`). npcw1: vanilla kills neither workcart.
#[crate::probe::hit]
pub fn space_is_clear(world: &World, e: Entity) -> bool {
    use rsf_physics::{Obb, QueryFilter, Volume};
    let Some(b) = crate::entity::bounds::world_bounds(world, e) else { return true };
    let obb = Obb { center: b.position, rotation: b.rotation, half: b.extents };
    let phys = world.resource::<crate::physics::Physics>();
    let mut refs = Vec::new();
    phys.world.overlap(&Volume::Box(obb), &QueryFilter::mask(1 << rsf_physics::layers::layer::VEHICLE_WORLD), &mut refs);
    let index = &world.resource::<crate::entity::NetIndex>().0;
    refs.iter().all(|&r| {
        let owner = phys.world.describe(r).map_or(0, |(_, o)| o);
        index.get(&crate::entity::NetId(owner)).is_some_and(|&o| o == e || crate::entity::bounds::parent_entity(world, o) == Some(e))
    })
}

/// port: TrainCar.Save's `baseTrain` for a spawned car (a loaded record keeps its own; `time` is
/// stamped per send): the bogie yaws and `itemStorageInstance` (OnChildAdded: the child of
/// `itemStoragePrefab`, among `kids`). Couplings are not ported (a workcart has none).
#[crate::probe::hit]
pub fn base_train(world: &World, e: Entity, info: &crate::truth::PrefabInfo, kids: &[Entity]) -> Option<BaseTrain> {
    if !info.is("TrainCar") {
        return None;
    }
    let yaws = world.get::<BogieYaws>(e).copied().unwrap_or(BogieYaws { front: 0.0, rear: 0.0, spawned: 0.0 });
    let want = info.fields.vehicle.as_ref().and_then(|v| v.storages.iter().find(|(k, _)| k == "itemStoragePrefab")).map(|s| s.1.as_str());
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let storage = kids.iter().filter_map(|&k| world.get::<Networkable>(k)).find(|n| {
        want.is_some_and(|w| prefabs.get(n.prefab_id).is_some_and(|p| p.path.to_lowercase() == w))
    });
    Some(BaseTrain {
        front_bogie_y_rot: yaws.front,
        rear_bogie_y_rot: yaws.rear,
        item_storage_id: NetworkableId(storage.map_or(0, |n| n.id.0)),
        ..Default::default()
    })
}

/// `TrainCar.decayTickSpacing`.
pub const DECAY_TICK_SPACING: f32 = 60.0;
