//! A finished boat's `AntiHackVelocity` (`adjustedVelocityMax`) and what reads it: the speed limit and the rudder.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_unity::arr::{V3, arr, magnitude, normalized, rotate, scale, vec3};
use rsf_unity::unity::transform::{Local, store, world_position};
use rsf_vehicle::player_boat::max_velocity;
use rsf_vehicle::player_boat::rudder::rudder_torque;

use super::Scene;
use crate::item_physics::live_water;
use crate::truth::Prefabs;
use crate::world::ocean_waves::Waves;

/// `adjustedVelocityMax`'s `refreshCooldown` and `refreshRandomRange`.
pub(super) const REFRESH: (f32, f32) = (1.2, 0.2);
/// `PlayerBoat.VelocityMax` (server var, default).
const VELOCITY_MAX: f32 = 15.0;
/// `PxForceMode`
const ACCELERATION: u32 = 3;

/// port: PlayerBoat.CalculateAdjustedMaxVelocity — of body `id` with its `planeFitPoints`.
#[crate::probe::hit]
pub(super) fn calculate_adjusted_max_velocity(world: &mut World, id: u32, plane_fit: [V3; 3]) -> f32 {
    let Some(st) = world.get_non_send::<Scene>().map(|s| s.world.state(id)) else { return VELOCITY_MAX };
    let level = |position, rotation| Local { position, rotation, scale: Vec3::ONE };
    let q = store(rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]));
    let at = plane_fit.map(|p| world_position(&[level(vec3(st.p), q), level(vec3(p), rsf_physics::Quat::IDENTITY)]));
    let depth = at.map(|p| live_water::water_info_for(world, p, false, false, Waves::FixedStep).overall_depth);
    let shore = world.get_resource::<crate::vehicle::shore_drift::ShoreMap>().map(|s| at.map(|p| s.0.coarse_distance(arr(p))));
    max_velocity(VELOCITY_MAX, &depth, &shore.unwrap_or([f32::MAX; 3]))
}

/// port: PlayerBoat.RudderTorque — on body `id`; `most`: `AntiHackVelocity()`.
#[crate::probe::hit]
pub(super) fn rudder(world: &mut World, boat: Entity, id: u32, reversing: bool, most: f32) {
    let steering = crate::vehicle::player_boat_steering::of(world, boat);
    let prefab = world.get::<crate::entity::Networkable>(boat).map(|n| n.prefab_id);
    let fields = prefab.and_then(|p| world.resource::<Prefabs>().get(p)?.fields.vehicle.as_ref()?.boat);
    let (Some(f), Some(mut s)) = (fields, world.get_non_send_mut::<Scene>()) else { return };
    let st = s.world.state(id);
    let Some(up) = rudder_torque(reversing, steering, f.steering_scale, st.v, forward(&st), most) else { return };
    // TODO(exact): that `AddRelativeTorque` turns by the body's own rotation is read from the bike's, not compared with a vanilla step
    s.world.add_force_torque(id, [0.0; 3], rotate(st.q, [0.0, up, 0.0]), ACCELERATION);
}

/// `transform.forward`
pub(super) fn forward(st: &rsf_physx::State) -> V3 {
    let q = store(rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]));
    rotate([q.x, q.y, q.z, q.w], [0.0, 0.0, 1.0])
}

/// Whether the boat is over the limit.
pub(super) fn too_fast(world: &World, id: u32, most: f32) -> bool {
    world.get_non_send::<Scene>().is_some_and(|s| magnitude(s.world.state(id).v) > most)
}

/// `rigidBody.linearVelocity.normalized * AntiHackVelocity()`
pub(super) fn limit(world: &mut World, id: u32, most: f32) {
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let st = s.world.state(id);
    s.world.set_velocity(id, scale(normalized(st.v), most), st.w);
}
