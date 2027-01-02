//! What water does to a thrown explosive: a beancan grenade goes out (`becomeDudInWater`), a flare or a
//! firecracker goes off (`waterCausesExplosion`).

use bevy_ecs::prelude::*;

use super::{Explosive, dud, fields, timed_port};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep;
use crate::truth::weapon::ExplosiveFields;

pub const CHECK: &str = "TimedExplosive.WaterCheck";
const PERIOD: f32 = 0.5;

/// `TimedExplosive.ServerInit`'s `InvokeRepeating(WaterCheck, 0, 0.5)`, for the prefabs water matters to.
pub(super) fn start(world: &mut World, e: Entity, f: &ExplosiveFields) {
    if f.consts.water_causes_explosion || f.dud.as_ref().is_some_and(|d| d.in_water) {
        invoke_lockstep::invoke_repeating(world, e, Invoke::ExplosiveWaterCheck, 0.0, PERIOD);
    }
}

/// port: DudTimedExplosive.WaterCheck — half under water: an NPC's explodes, any other becomes a dud and
/// stops its checks and its fuse; else the base's (`timed_port::water_check`).
#[crate::probe::hit]
pub fn check(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    let factor = crate::vehicle::shore_drift::water_factor(world, e);
    if f.dud.as_ref().is_some_and(|d| d.in_water) && factor >= 0.5 {
        if dud::npc_thrown(world, e) {
            return super::explode(world, e);
        }
        dud::become_dud(world, e);
        invoke_lockstep::cancel(world, e, Invoke::ExplosiveWaterCheck);
        if let Some(mut x) = world.get_mut::<Explosive>(e) {
            x.explode_at = None;
        }
        return;
    }
    timed_port::water_check(world, e, &f, factor);
    if world.get_entity(e).is_ok() {
        invoke_lockstep::rearm(world, e, Invoke::ExplosiveWaterCheck, PERIOD);
    }
}
