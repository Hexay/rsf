//! A finished boat's sails: their force and torque, and `PlayerBoat.VehicleFixedUpdate`'s cap on them and the
//! engines together.

use bevy_ecs::prelude::*;
use rsf_unity::arr::{V3, add, arr, div, dot, magnitude, normalized, scale, sqr_magnitude};
use rsf_vehicle::player_boat::parts::Sail;
use rsf_vehicle::player_boat::sails::{Pull, calc_sails_forces};

use super::Scene;
use crate::deployable::{ctx, sail};

/// The greatest acceleration of sails and engines together.
const MOST_ACCELERATION: f32 = 13.0;

/// Notes `timeUntilLoweredRaised` = `delay` from now.
pub fn starts_moving(world: &mut World, sail: Entity, delay: f32) {
    let until = crate::determinism::start::time(world) + delay;
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.sail_waits.insert(sail, until);
    }
}

/// A new sail: its prefab has both cloth colliders active until `ToggleColliders` first runs.
pub fn spawned(world: &mut World, sail: Entity) {
    let added = world.get_non_send_mut::<Scene>().is_some_and(|mut s| s.fresh_sails.insert(sail));
    if added {
        crate::entity::colliders::move_colliders(world, sail);
    }
}

/// `ToggleColliders` ran.
pub fn toggled(world: &mut World, sail: Entity) {
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.fresh_sails.remove(&sail);
    }
}

pub fn is_fresh(world: &World, sail: Entity) -> bool {
    world.get_non_send::<Scene>().is_some_and(|s| s.fresh_sails.contains(&sail))
}

/// Drops what is kept of sails that are gone.
pub(super) fn forget_gone(world: &mut World) {
    let gone: Vec<Entity> = match world.get_non_send::<Scene>() {
        Some(s) => s.sail_waits.keys().chain(s.fresh_sails.iter()).copied().filter(|&e| world.get_entity(e).is_err()).collect(),
        None => return,
    };
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        for e in gone {
            s.sail_waits.remove(&e);
            s.fresh_sails.remove(&e);
        }
    }
}

/// The boat's sails with thrust at `now`, in `children` order.
pub(super) fn pulls(world: &World, boat: Entity, now: f32) -> Vec<Pull> {
    let sails = super::player_boat::children(world, boat).iter().filter(|&&e| ctx::is(world, e, sail::CLASS));
    let all = sails.filter_map(|&e| {
        let field = |name| sail::field(world, e, name);
        let until = world.get_non_send::<Scene>().and_then(|s| s.sail_waits.get(&e).copied()).unwrap_or(0.0);
        let sail = Sail {
            id: ctx::net_id(world, e),
            flags: ctx::flags(world, e),
            max_thrust: field("maxThrust")?,
            lower_duration: field("LowerDuration")?,
            raise_duration: field("RaiseDuration")?,
            until,
        };
        let (at, q) = crate::children::parenting::world_pose(world, e)?;
        Some(Pull::new(sail.current_thrust(now), arr(at), [q.x, q.y, q.z, q.w]))
    });
    all.filter(|p| p.thrust > 0.0).collect()
}

/// `VehicleFixedUpdate`'s cap: the force at most 13 m/s² on `mass`, the torque times the ratio of the squared forces.
/// `HandleCannonAttackSlowdown` multiplies by exactly 1: `CannonHitSlowdownMultiplier` is 0.
fn capped(force: V3, torque: V3, mass: f32) -> (V3, V3) {
    if magnitude(force) <= 0.1 {
        return ([0.0; 3], torque);
    }
    let over = sqr_magnitude(div(force, mass)) > MOST_ACCELERATION * MOST_ACCELERATION;
    let out = if over { scale(normalized(force), mass * MOST_ACCELERATION) } else { force };
    let ratio = (f64::from(sqr_magnitude(out)) / f64::from(sqr_magnitude(force))) as f32;
    (out, scale(torque, ratio))
}

/// The sails' pull on the boat's body `id` with the `engines`' force and torque; whether it is `reversing`: pushed, and
/// not ahead.
pub(super) fn push(world: &mut World, id: u32, pulls: &[Pull], engines: (V3, V3), mass: f32) -> bool {
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return false };
    let (st, com) = (s.world.state(id), s.world.mass_frame(id).com_pose);
    let sails = calc_sails_forces(pulls, add([com[0], com[1], com[2]], st.p));
    let sum = add(sails.0, engines.0);
    let (force, torque) = capped(sum, add(sails.1, engines.1), mass);
    s.world.add_force_torque(id, force, torque, 0);
    magnitude(sum) > 0.1 && dot(force, super::player_boat_speed::forward(&st)) <= 0.0
}
