//! A finished boat's `PlayerBoat.VehicleFixedUpdate`, before the step's Buoyancy: its sails, `BaseBoat`'s part, then its
//! damping.
//! TODO(exact): engines, rudder and steering, anchor, beaching (`HandleBeachedPushing`), a dying boat's sinking
//! (`UpdateBuoyancy`), the `AntiHackVelocity` limit and its random refresh, passengers thrown off a flipped boat,
//! `BuoyancySleep`'s kinematic boat, a sail's cloth collider that changes on a held boat (`ToggleColliders`: Unity takes the tensor again).

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_unity::arr::{V3, vec3};
use rsf_vehicle::boat::Boat;
use rsf_vehicle::player_boat::drag::get_drag;

use super::buoyancy_defs::Def;
use super::{Scene, player_boat_points, player_boat_sails};
use crate::entity::bounds::rotation_of;
use crate::entity::saved::Restored;

/// `CalculateDesiredDrag` without thrust.
const ADRIFT_DRAG: f32 = 1.5;
/// `desiredDrag`'s `refreshCooldown` and `refreshRandomRange`.
const DRAG_REFRESH: (f32, f32) = (1.0, 0.5);

/// `TimeCachedValue<float>`: its value and when `cooldown` read 0.
#[derive(Debug, Clone, Copy)]
struct Cached {
    value: f32,
    zero: f32,
}

/// What a boat keeps between steps.
#[derive(Debug, Clone, Default)]
struct State {
    /// `dragByAngle`: damping per direction of travel, and the step between them in degrees.
    drag_table: Option<(Vec<f32>, i32)>,
    desired_drag: Option<Cached>,
    /// `BaseBoat`'s `pidController`.
    base: Boat,
}

/// A held boat's own Buoyancy, `planeFitPoints` and state.
pub(super) struct Own {
    pub def: Arc<Def>,
    pub plane_fit: [V3; 3],
    step: State,
}

/// `Init`'s `CalculateBuoyancy` and the frame's `BakeDragAngles`, as boat `e` joins the scene where `Init` found it.
pub(super) fn joined(world: &mut World, e: Entity, p: [f32; 3]) {
    let size = world.get::<Restored>(e).and_then(|r| r.0.player_boat.as_deref()).map(|b| rsf_physics::v3(b.size.x, b.size.y, b.size.z));
    let (Some(size), Some(prefab)) = (size.filter(|_| super::player_boat::is(world, e)), super::buoyancy_defs::of(world, e)) else { return };
    let (at, q) = (vec3(p), rotation_of(world, e));
    let (def, plane_fit) = player_boat_points::calculate_buoyancy(&prefab, at, q, size);
    let drag_table = super::player_boat_drag::bake(world, e, at, q);
    tracing::debug!(target: "physx_trace", "boat {e:?} drag {drag_table:?}");
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.player_boats.insert(e, Own { def: Arc::new(def), plane_fit, step: State { drag_table, ..State::default() } });
    }
}

/// `desiredDrag.ForceNextRun()`: the next step takes it again.
pub fn force_desired_drag(world: &mut World, boat: Entity) {
    if let Some(mut s) = world.get_non_send_mut::<Scene>()
        && let Some(b) = s.player_boats.get_mut(&boat)
    {
        b.step.desired_drag = None;
    }
}

/// A held boat's `dragByAngle.dragByDirectionOfTravel`.
pub fn drag_table(world: &World, e: Entity) -> Option<&[f32]> {
    let (table, _) = world.get_non_send::<Scene>()?.player_boats.get(&e)?.step.drag_table.as_ref()?;
    Some(table)
}

/// port: PlayerBoat.VehicleFixedUpdate — of the boat's body `id` at fixed time `now`; see the module's TODOs.
#[crate::probe::hit]
pub(super) fn fixed_update(world: &mut World, e: Entity, id: u32, now: f32, mass: f32) {
    let pulls = player_boat_sails::pulls(world, e, now);
    let engine_on = !pulls.is_empty();
    if engine_on && in_water(world, e) {
        player_boat_sails::push(world, id, &pulls, mass);
    }
    let Some(mut state) = world.get_non_send_mut::<Scene>().and_then(|mut s| Some(std::mem::take(&mut s.player_boats.get_mut(&e)?.step))) else { return };
    let dead = crate::combat::state::is_dead(world, e);
    super::boat_forces::fixed_update(world, e, &mut state.base, engine_on, dead);
    let linear = desired_drag(world, id, &mut state, engine_on, now);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let angular = s.buoyancy.get(&e).map(|b| b.damping.1);
    if let Some(b) = s.player_boats.get_mut(&e) {
        b.step = state;
    }
    if let Some(angular) = angular {
        super::buoyancy_defs::set_damping(&mut s, e, id, linear, angular);
    }
}

/// `Buoyancy.InWater`
fn in_water(world: &World, e: Entity) -> bool {
    let Some(s) = world.get_non_send::<Scene>() else { return false };
    s.buoyancy.get(&e).zip(s.player_boats.get(&e)).is_some_and(|(b, own)| b.submerged > own.def.required_submerged_fraction)
}

/// `desiredDrag.Get(false)`: `CalculateDesiredDrag` again once `cooldown` ran out.
/// port: PlayerBoat.CalculateDesiredDrag
#[crate::probe::hit]
fn desired_drag(world: &mut World, id: u32, state: &mut State, thrust: bool, now: f32) -> f32 {
    if let Some(c) = state.desired_drag
        && now - c.zero < DRAG_REFRESH.0
    {
        return c.value;
    }
    // the generic `Get` is not censused: its draw is the Unity message's (as the kayak's)
    let drawn = crate::rand::shared::isolated_or_recorded_range(world, "PlayerBoat", rsf_vehicle::kayak::DRAG_SITE, 0.0, DRAG_REFRESH.1);
    let value = match world.get_non_send::<Scene>().map(|s| s.world.state(id)) {
        Some(st) if thrust => {
            let q = crate::math::unity::transform::store(rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]));
            // `localToWorldMatrix.MultiplyVector` of a unit axis: that column
            let [x, y, z, _] = rsf_unity::unity::matrix::trs(vec3(st.p), q, Vec3::ONE);
            get_drag(state.drag_table.as_ref(), [x[2], y[2], z[2]], [x[1], y[1], z[1]], st.v)
        }
        _ => ADRIFT_DRAG,
    };
    state.desired_drag = Some(Cached { value, zero: now + drawn });
    value
}
