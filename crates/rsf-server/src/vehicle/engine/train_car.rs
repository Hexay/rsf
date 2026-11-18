//! `TrainCar`'s spawn-time side: `ServerInit`'s invokes (cadence only: `UpdateClients` and
//! `DecayTick` bodies are not ported) and `Spawn`'s snap onto the track (`train_track`).

use bevy_ecs::prelude::*;

use rsf_physics::v3;

use super::train_track;
use crate::entity::bounds::StoredRotation;
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::{Networkable, Transform};
use crate::math::unity as u;
use crate::truth::trains::TrainTracks;

pub const UPDATE_CLIENTS: &str = "TrainCar.UpdateClients";
pub const DECAY_TICK: &str = "TrainCar.DecayTick";

/// port: TrainCar.ServerInit — `InvokeRandomized(UpdateClients, 0, 0.15, 0.02)` and
/// `InvokeRandomized(DecayTick, Random.Range(20, 40), decayTickSpacing, decayTickSpacing × 0.1)`
/// (60 s on every train prefab: truth trains.json `decayTickSpacing`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let prefab = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    if !prefab.and_then(|p| world.resource::<crate::truth::Prefabs>().get(p)).is_some_and(|i| i.is("TrainCar")) {
        return;
    }
    invoke_randomized(world, e, UPDATE_CLIENTS, 0.0, 0.15, 0.02);
    let first = crate::rand::unpinned_range(world, "TrainCar.ServerInit", 20.0, 40.0);
    invoke_randomized(world, e, DECAY_TICK, first, DECAY_TICK_SPACING, DECAY_TICK_SPACING * 0.1);
    spawn(world, e);
}

/// port: TrainCar.Spawn — onto the track nearest the front bogie (15 m): the front wheel at its
/// spline point, the rear `distFrontToBackWheel` back along the track (ServerInit's, from the
/// spawn pose), the car between them. TODO: `SpaceIsClear`'s kill, the bogie yaws, a rear at the
/// end of the line (`rearAtEndOfLine` re-walk), track user registration.
#[crate::probe::hit]
fn spawn(world: &mut World, e: Entity) {
    let Some(tracks) = world.get_resource::<TrainTracks>() else { return };
    let Some(car) = world.get::<Networkable>(e).and_then(|n| tracks.cars.get(&n.prefab_id)).copied() else { return };
    let (pos, rot) = crate::entity::bounds::world_frame(world, e);
    let front = pos + u::rotate(rot, car.front_bogie);
    let rear = pos + u::rotate(rot, car.rear_bogie);
    let front_to_back = u::magnitude(front - rear);
    let Some((s, at)) = train_track::find_track_near(tracks, front, 15.0) else { return };
    let forward = u::rotate(rot, v3(0.0, 0.0, 1.0));
    let (front_at, _) = train_track::position_and_tangent(tracks, s, at, forward);
    let back = train_track::move_along(tracks, s, at, forward, -front_to_back);
    let (rear_at, _) = train_track::position_and_tangent(tracks, back.spline, back.dist, forward);
    let dir = u::normalized_v(front_at - rear_at);
    let look = u::look_rotation(dir, v3(0.0, 1.0, 0.0));
    let position = front_at - u::rotate(look, car.front_bogie);
    let rotation = if u::magnitude(dir) == 0.0 { rsf_physics::Quat::IDENTITY } else { look };
    let stored = StoredRotation::new(rotation);
    let b = |v: f32| v.to_bits();
    tracing::debug!(target: "rsf_server::vehicle::train", "train car spawn on spline {s} at {at}: {:08x},{:08x},{:08x}", b(position.x), b(position.y), b(position.z));
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = position.into();
        tf.rotation = stored.euler;
    }
    world.entity_mut(e).insert(stored);
}

/// `TrainCar.decayTickSpacing`.
const DECAY_TICK_SPACING: f32 = 60.0;
