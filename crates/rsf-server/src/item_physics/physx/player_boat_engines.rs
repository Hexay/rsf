//! A finished boat's small engines: which run, the fuel each step burns, their force and torque.

use bevy_ecs::prelude::*;
use rsf_unity::arr::{V3, add, arr};
use rsf_vehicle::player_boat::engines::{Push, calc_engines_forces};

use super::Scene;
use crate::base::flags::ON;
use crate::deployable::{ctx, sail, small_engine};

fn running(world: &World, boat: Entity) -> Vec<Entity> {
    let on = |&e: &Entity| ctx::is(world, e, small_engine::CLASS) && ctx::has(world, e, ON);
    super::player_boat::children(world, boat).iter().copied().filter(on).collect()
}

/// `EngineThrust` is not 0.
pub(super) fn any_thrust(world: &World, boat: Entity) -> bool {
    running(world, boat).into_iter().any(|e| max_thrust(world, e) > 0.0)
}

/// `MaxThrust`; `MaxThrustMultiplier` (server var, default) 1.
fn max_thrust(world: &World, e: Entity) -> f32 {
    sail::field(world, e, "maxThrust").unwrap_or(0.0)
}

/// `CalcEnginesForces` of boat `boat`'s body `id`, in water; its engines burn the step's fuel.
pub(super) fn forces(world: &mut World, boat: Entity, id: u32, now: f32) -> (V3, V3) {
    let mut pushes = Vec::new();
    for e in running(world, boat) {
        let thrust = max_thrust(world, e);
        if thrust < f32::from_bits(1) || !small_engine::try_use_fuel(world, e, now) {
            continue;
        }
        let reverse = ctx::has(world, e, small_engine::IN_REVERSE).then(|| -sail::field(world, e, "ReverseSpeedRatio").unwrap_or(0.0));
        if let Some((at, q)) = crate::children::parenting::world_pose(world, e) {
            pushes.push(Push::new(thrust, reverse, arr(at), [q.x, q.y, q.z, q.w]));
        }
    }
    let steering = crate::vehicle::player_boat_steering::of(world, boat);
    let Some(s) = world.get_non_send::<Scene>() else { return Default::default() };
    let (st, com) = (s.world.state(id), s.world.mass_frame(id).com_pose);
    calc_engines_forces(&pushes, add([com[0], com[1], com[2]], st.p), super::player_boat_speed::forward(&st), steering)
}
