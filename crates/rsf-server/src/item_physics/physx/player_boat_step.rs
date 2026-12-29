//! A finished boat's `PlayerBoat.VehicleFixedUpdate`, before the step's Buoyancy: its sails, engines and rudder, `BaseBoat`'s
//! part, then its damping and speed limit.
//! TODO(exact): beaching (`HandleBeachedPushing`), a dying boat's sinking (`UpdateBuoyancy`), passengers
//! thrown off a flipped boat, `BuoyancySleep`'s kinematic boat, a sail's cloth collider that changes on a held boat
//! (`ToggleColliders`: Unity takes the tensor again).

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_unity::arr::{V3, vec3};
use rsf_vehicle::boat::Boat;
use rsf_vehicle::player_boat::drag::get_drag;
use rsf_vehicle::player_boat::rudder::rudder_in_deadzone;

use super::buoyancy_defs::Def;
use super::{Scene, player_boat_engines, player_boat_points, player_boat_sails, player_boat_speed as speed};
use crate::entity::bounds::rotation_of;
use crate::entity::saved::Restored;
use crate::vehicle::{player_boat_anchored::anchored, player_boat_steering};

/// `CalculateDesiredDrag` without thrust.
const ADRIFT_DRAG: f32 = 1.5;
/// `desiredDrag`'s `refreshCooldown` and `refreshRandomRange`.
const DRAG_REFRESH: (f32, f32) = (1.0, 0.5);
/// The tap's site around both refreshes' draws, in the step's order: speed limit, then drag (RandTap.cs).
const DRAW_SITE: &str = "PlayerBoat.VehicleFixedUpdate";

/// `TimeCachedValue<float>`: its value and when `cooldown` read 0; `None` runs next.
#[derive(Debug, Clone, Copy, Default)]
struct TimeCached(Option<(f32, f32)>);

impl TimeCached {
    /// port: TimeCachedValue.Get — not forced.
    fn get(&mut self, world: &mut World, now: f32, (cooldown, random): (f32, f32), update: impl FnOnce(&mut World) -> f32) -> f32 {
        if let Some((value, zero)) = self.0
            && now - zero < cooldown
        {
            return value;
        }
        let drawn = crate::rand::shared::isolated_or_recorded_range(world, "PlayerBoat", DRAW_SITE, 0.0, random);
        let value = update(world);
        self.0 = Some((value, now + drawn));
        value
    }
}

/// What a boat keeps between steps.
#[derive(Debug, Clone, Default)]
struct State {
    /// `dragByAngle`: damping per direction of travel, and the step between them in degrees.
    drag_table: Option<(Vec<f32>, i32)>,
    desired_drag: TimeCached,
    adjusted_velocity_max: TimeCached,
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
    let (mut def, plane_fit) = player_boat_points::calculate_buoyancy(&prefab, at, q, size);
    def.flow_force_disabled = anchored(world, e);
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
        b.step.desired_drag = TimeCached(None);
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
    let held = |s: &mut Scene| s.player_boats.get_mut(&e).map(|b| (std::mem::take(&mut b.step), b.plane_fit));
    let Some((mut state, plane_fit)) = world.get_non_send_mut::<Scene>().and_then(|mut s| held(&mut s)) else { return };
    let most = state.adjusted_velocity_max.get(world, now, speed::REFRESH, |world| speed::calculate_adjusted_max_velocity(world, id, plane_fit));
    let too_fast = speed::too_fast(world, id, most);
    let pulls = player_boat_sails::pulls(world, e, now);
    let thrusts = |world: &World| !pulls.is_empty() || player_boat_engines::any_thrust(world, e);
    let anchored = anchored(world, e);
    let engine_on = |world: &World| (!anchored && thrusts(world)) || !rudder_in_deadzone(player_boat_steering::of(world, e));
    if engine_on(world) && !anchored {
        let reversing = !too_fast && in_water(world, e) && {
            let engines = player_boat_engines::forces(world, e, id);
            player_boat_sails::push(world, id, &pulls, engines, mass)
        };
        speed::rudder(world, e, id, reversing, most);
    }
    // asked again: an engine out of fuel went off
    let engine_on = engine_on(world);
    if !engine_on {
        player_boat_steering::centre(world, e);
    }
    let thrust = thrusts(world);
    let dead = crate::combat::state::is_dead(world, e);
    super::boat_forces::fixed_update(world, e, &mut state.base, engine_on, dead);
    let table = state.drag_table.as_ref();
    let linear = state.desired_drag.get(world, now, DRAG_REFRESH, |world| calculate_desired_drag(world, id, table, thrust));
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let angular = s.buoyancy.get(&e).map(|b| b.damping.1);
    if let Some(b) = s.player_boats.get_mut(&e) {
        b.step = state;
    }
    if let Some(angular) = angular {
        super::buoyancy_defs::set_damping(&mut s, e, id, linear, angular);
    }
    if too_fast {
        speed::limit(world, id, most);
    }
}

/// `Buoyancy.InWater`
fn in_water(world: &World, e: Entity) -> bool {
    let Some(s) = world.get_non_send::<Scene>() else { return false };
    s.buoyancy.get(&e).zip(s.player_boats.get(&e)).is_some_and(|(b, own)| b.submerged > own.def.required_submerged_fraction)
}

/// port: PlayerBoat.CalculateDesiredDrag
#[crate::probe::hit]
fn calculate_desired_drag(world: &mut World, id: u32, table: Option<&(Vec<f32>, i32)>, thrust: bool) -> f32 {
    let Some(st) = world.get_non_send::<Scene>().map(|s| s.world.state(id)).filter(|_| thrust) else { return ADRIFT_DRAG };
    let q = crate::math::unity::transform::store(rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]));
    // `localToWorldMatrix.MultiplyVector` of a unit axis: that column
    let [x, y, z, _] = rsf_unity::unity::matrix::trs(vec3(st.p), q, Vec3::ONE);
    get_drag(table, [x[2], y[2], z[2]], [x[1], y[1], z[1]], st.v)
}
