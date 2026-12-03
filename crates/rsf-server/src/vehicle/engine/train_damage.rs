//! TrainEngine's engine damage: hits near the engine collider add up in an `EngineDamageOverTime`
//! and, past `engineDamageToSlow` within `engineDamageTimeframe`, set Reserved10 (engine slowed)
//! for `engineSlowedTime`.

use bevy_ecs::prelude::*;

use crate::base::flags;
use crate::combat::hit::HitInfo;
use crate::entity::Networkable;
use crate::entity::invoke::Invoke;
use crate::math::unity;
use crate::truth::vehicle_engine::EngineFields;

pub const RESET_ENGINE_TO_NORMAL: &str = "TrainEngine.ResetEngineToNormal";

fn fields(world: &World, e: Entity) -> Option<(u32, EngineFields)> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let info = world.resource::<crate::truth::Prefabs>().get(id)?;
    Some((id, info.fields.vehicle.as_ref()?.engine?))
}

/// `engineLocalOffset` (set in TrainEngine.ServerInit; a prefab constant): the `engineWorldCol`
/// box's centre in root space, from its root-relative pose (fieldposes.json).
fn engine_local_offset(world: &World, prefab: u32) -> Option<rsf_physics::Vec3> {
    let pose = world.resource::<crate::truth::Prefabs>().field_poses.get(prefab, "engineWorldCol")?;
    let crate::truth::field_poses::FieldShape::Box { center, .. } = pose.shape else { return None };
    Some(pose.position + unity::rotate(pose.rotation, center))
}

/// port: TrainEngine.Hurt's engine part — `engineDamage.TakeDamage(total)` for a hit within √2 m
/// of `engineLocalOffset`.
#[crate::probe::hit]
pub fn hurt(world: &mut World, e: Entity, info: &HitInfo) {
    let Some((prefab, f)) = fields(world, e) else { return };
    let Some(offset) = engine_local_offset(world, prefab) else { return };
    if unity::sqr_magnitude(offset - info.hit_position_local) < 2.0 {
        take_damage(world, e, &f, info.damage_types.total());
    }
}

/// port: EngineDamageOverTime.TakeDamage
#[crate::probe::hit]
fn take_damage(world: &mut World, e: Entity, f: &EngineFields, amount: f32) {
    let now = crate::determinism::start::time(world);
    let Some(mut v) = world.get_mut::<crate::vehicle::Vehicle>(e) else { return };
    v.engine_damage.push((now, amount));
    if recent_damage(&mut v.engine_damage, now, f.damage_timeframe) > f.damage_to_slow {
        v.engine_damage.clear();
        on_engine_took_heavy_damage(world, e, f);
    }
}

/// port: EngineDamageOverTime.GetRecentDamage — newest first until one is older than `max_seconds`;
/// the entries up to it are dropped unless it is the first (vanilla's `num2 > 0`).
#[crate::probe::hit]
pub fn recent_damage(recent: &mut Vec<(f32, f32)>, now: f32, max_seconds: f32) -> f32 {
    let mut num = 0.0f32;
    let mut i = recent.len() as isize - 1;
    while i >= 0 {
        let (time, amount) = recent[i as usize];
        if now > time + max_seconds {
            break;
        }
        num += amount;
        i -= 1;
    }
    if i > 0 {
        recent.drain(..=i as usize);
    }
    num
}

/// port: TrainEngine.OnEngineTookHeavyDamage
#[crate::probe::hit]
fn on_engine_took_heavy_damage(world: &mut World, e: Entity, f: &EngineFields) {
    flags::set(world, e, flags::RESERVED10, true);
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::ResetEngineToNormal, f.slowed_time);
}

/// port: TrainEngine.ResetEngineToNormal
#[crate::probe::hit]
pub fn reset_engine_to_normal(world: &mut World, e: Entity) {
    flags::set(world, e, flags::RESERVED10, false);
}
