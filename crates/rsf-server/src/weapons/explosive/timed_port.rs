//! `TimedExplosive` leftovers (TimedExplosive.cs:132-134, 184-212, 253-279, 296-300, 469-477,
//! 507-548, 602-617, 654-670, 739-742). Breadth pass: unwired. The Rigidbody/Collider state
//! `IsStuck` reads is passed in (`Motion`): ours' `Body` doesn't say which one it models.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::{Explosive, explode};
use crate::truth::weapon::ExplosiveFields;
use crate::weapons::world_object::Parented;

/// `GetComponent<Rigidbody>()` / `GetComponent<Collider>()` as `IsStuck` sees them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Motion {
    /// A Rigidbody that is not kinematic.
    pub dynamic_body: bool,
    pub collider_enabled: bool,
}

/// port: TimedExplosive.PositionTickFixedTime — true.
#[crate::probe::hit]
pub fn position_tick_fixed_time() -> bool {
    true
}

/// port: TimedExplosive.AlwaysRunWaterCheck — false on the base class.
#[crate::probe::hit]
pub fn always_run_water_check() -> bool {
    false
}

/// port: TimedExplosive.GetNetworkTime — `Time.fixedTime`.
#[crate::probe::hit]
pub fn get_network_time(fixed_time: f32) -> f32 {
    fixed_time
}

/// port: TimedExplosive.GetDamageList — `server.explosive_testing_mode`: 1 Explosion; a player
/// takes `playerDamage` when it has entries; else `damageTypes`.
/// TODO(exact): `radius::damage_list` is the live (private) copy without the testing mode.
#[crate::probe::hit]
pub fn get_damage_list(f: &ExplosiveFields, target_is_player: bool, explosive_testing_mode: bool) -> Vec<(usize, f32)> {
    if explosive_testing_mode {
        return vec![(crate::combat::damage::EXPLOSION, 1.0)];
    }
    if target_is_player && !f.player_damage.is_empty() {
        return f.player_damage.clone();
    }
    f.damage_types.clone()
}

/// port: TimedExplosive.WaterCheck — `waterCausesExplosion && WaterFactor() >= 0.5` explodes.
#[crate::probe::hit]
pub fn water_check(world: &mut World, e: Entity, f: &ExplosiveFields, water_factor: f32) {
    if f.consts.water_causes_explosion && water_factor >= 0.5 {
        super::explode_virtual(world, e);
    }
}

/// port: TimedExplosive.ProjectileImpact — keep the hit normal, explode.
#[crate::probe::hit]
pub fn projectile_impact(world: &mut World, e: Entity, normal: PVec3) {
    if let Some(mut x) = world.get_mut::<Explosive>(e) {
        x.hit_normal = Some(normal);
    }
    explode(world, e);
}

/// port: TimedExplosive.Save — `base.Save` only (Dud/RF overrides: `super::save`).
#[crate::probe::hit]
pub fn save() {}

/// port: TimedExplosive.IsStuck — no dynamic Rigidbody, no enabled Collider (unless bypassed),
/// and a valid parent.
#[crate::probe::hit]
pub fn is_stuck(world: &World, e: Entity, m: Motion, bypass_collider_check: bool) -> bool {
    if m.dynamic_body {
        return false;
    }
    if !bypass_collider_check && m.collider_enabled {
        return false;
    }
    parent(world, e).is_some()
}

fn parent(world: &World, e: Entity) -> Option<Entity> {
    world.get::<Parented>(e).map(|p| p.parent).filter(|&p| world.get_entity(p).is_ok())
}

fn is_class(world: &World, e: Entity, class: &str) -> bool {
    world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(class))
}

/// port: TimedExplosive.ExplosionCenter — stuck to a vehicle or ballista: 0.1 m behind the
/// bounds' back face; else `CenterPoint()`.
#[crate::probe::hit]
pub fn explosion_center(world: &World, e: Entity, m: Motion) -> PVec3 {
    let center = crate::entity::bounds::center_point(world, e);
    if is_stuck(world, e, m, false)
        && parent(world, e).is_some_and(|p| is_class(world, p, "BaseVehicle") || is_class(world, p, "BallistaGun"))
        && let Some(obb) = crate::entity::bounds::world_bounds(world, e)
    {
        return center - obb.forward * (obb.extents.z + 0.1);
    }
    center
}

/// `TimedExplosive.lastPosition` (`CheckClippingThroughWalls`).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct LastPosition(pub PVec3);

/// port: TimedExplosive.FixedUpdate
#[crate::probe::hit]
pub fn fixed_update(world: &mut World, e: Entity, f: &ExplosiveFields, m: Motion) {
    check_clipping_through_walls(world, e, f, m);
}

/// port: TimedExplosive.CheckClippingThroughWalls — a stuck explosive whose centre moved through
/// a building block (layer 2097152) is moved back and force-exploded.
/// TODO(exact): `forceRunClippingChecks` and the `ShouldBypassClippingWallCheck` overrides
/// aren't in the truth fields (false here); `ForceExplode`'s dud/RF parts.
#[crate::probe::hit]
pub fn check_clipping_through_walls(world: &mut World, e: Entity, f: &ExplosiveFields, m: Motion) {
    if !f.can_stick {
        return;
    }
    let last = world.get::<LastPosition>(e).map_or(PVec3::ZERO, |l| l.0);
    let now = crate::entity::bounds::center_point(world, e);
    if last == PVec3::ZERO || parent(world, e).is_none() {
        world.entity_mut(e).insert(LastPosition(now));
        return;
    }
    let delta = now - last;
    world.entity_mut(e).insert(LastPosition(now));
    if last == now || !is_stuck(world, e, m, true) {
        return;
    }
    let mut hits = Vec::new();
    let dist = crate::math::unity::magnitude(delta);
    // `new Ray(from, dir)` stores `dir.normalized`.
    crate::physics::game_port::trace_all(world, last, crate::math::unity::normalized_v(delta), 0.0, dist, 2_097_152, None, &mut hits);
    let block = hits.iter().any(|h| crate::building::vis::entity_of(world, h.owner).is_some_and(|o| world.get::<crate::building::block::Block>(o).is_some()));
    if block {
        if let Some(mut t) = world.get_mut::<crate::entity::Transform>(e) {
            t.position = (PVec3::from(t.position) - delta).into();
        }
        explode(world, e);
    }
}

/// port: TimedExplosive.DoBounceEffect — at most every 0.2 s, not while a Rigidbody moves
/// slower than 1 m/s; the effect is broadcast at the position.
/// Returns the effect to run, updating `last_bounce`.
#[crate::probe::hit]
pub fn do_bounce_effect(f: &ExplosiveFields, now: f32, last_bounce: &mut f32, rb_speed: Option<f32>) -> Option<String> {
    let fx = f.bounce_effect.clone()?;
    if now - *last_bounce < 0.2 {
        return None;
    }
    if rb_speed.is_some_and(|s| s < 1.0) {
        return None;
    }
    *last_bounce = now;
    Some(fx)
}
