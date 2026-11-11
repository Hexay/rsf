//! `AutoTurret.FireAttachedGun` → `BaseProjectile.ServerUse` with the centre muzzle as origin
//! (no owner player: the turret is the initiator, `turretDamageScale`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::{Brain, aim, scan, time};
use crate::clocks::sentry::scan::{blocks_projectiles, trace_all};
use crate::combat::hit::HitInfo;
use crate::entity::attack::AttackCooldown;
use crate::guns::broadcast::{SIGNAL_ATTACK, forced_projectile_effect, signal_broadcast_with_fallback};
use crate::guns::fired::Modifier;
use crate::guns::magazine::{Magazine, ammo_def, modify_ammo_count, weapon_fields};

/// `ServerUse`'s trace.
const MASK: i32 = 1_220_225_793;
const RANGE: f32 = 300.0;
const SIGNAL_DRY_FIRE: i32 = 2;

/// port: AutoTurret.FireAttachedGun (no `ITurretNotify` guns)
#[crate::probe::hit]
pub fn fire_attached_gun(world: &mut World, e: Entity, b: &Brain, w: Entity, _target: Option<Entity>, damage_modifier: f32, speed_modifier: f32) {
    if !scan::is_online(world, e) {
        return;
    }
    let (from, fwd) = aim::center_muzzle(world, e, b);
    server_use(world, e, w, from, fwd, damage_modifier, speed_modifier);
}

/// `StartAttackCooldownRaw` on the turret's clock.
fn start_cooldown(world: &mut World, w: Entity, cooldown: f32) {
    let next_attack_time = time(world) + cooldown;
    world.entity_mut(w).insert(AttackCooldown { next_attack_time });
}

/// port: BaseProjectile.ServerUse(HeldEntityServerUseParams) for a turret's gun: no shield,
/// `ColliderInfo` or NPC-faction filters; a hit is processed at once (vanilla delays one whose
/// flight passes 0.2 s: beyond a turret's 30 m for every bullet).
#[crate::probe::hit]
fn server_use(world: &mut World, turret: Entity, w: Entity, from: Vec3, fwd: Vec3, damage_modifier: f32, speed_modifier: f32) {
    let now = time(world);
    if world.get::<AttackCooldown>(w).is_some_and(|c| now < c.next_attack_time) {
        return;
    }
    let (Some(f), Some(m)) = (weapon_fields(world, w), world.get::<Magazine>(w).copied()) else { return };
    if m.contents <= 0 {
        signal_broadcast_with_fallback(world, w, SIGNAL_DRY_FIRE, 0, None, 0.0);
        start_cooldown(world, w, 1.0);
        return;
    }
    modify_ammo_count(world, w, -1);
    start_cooldown(world, w, f.repeat_delay);
    let Some(ammo) = ammo_def(world, m.ammo_type) else { return };
    let attack_fx = ammo.attack_effect_override.clone().or(f.attack_fx.clone());
    signal_broadcast_with_fallback(world, w, SIGNAL_ATTACK, 0, attack_fx.as_deref(), f.max_attack_effect_distance);
    let velocity = ammo.projectile_velocity * speed_modifier;
    let burst = f.is_burst_weapon && !crate::guns::fire::burst_disabled(&f, crate::deployable::ctx::flags(world, w));
    let cone = ammo.projectile_spread + f.aim_cone * if burst { f.internal_burst_aim_cone_scale } else { 1.0 };
    for _ in 0..ammo.num_projectiles {
        let dir = crate::weapons::launcher::aim_cone_direction(world, cone, fwd);
        let mut distance = 0.0;
        for (h, ent) in trace_all(world, from, dir, RANGE, MASK) {
            if damage_modifier == 0.0 {
                break;
            }
            let Some(x) = ent.filter(|&x| x != w && x != turret && world.get_entity(x).is_ok()) else { continue };
            if !crate::entity::guards::visible_from(world, x, from, h.point, RANGE) {
                continue;
            }
            let mut info = HitInfo {
                initiator: Some(turret),
                weapon: Some(w),
                do_hit_effects: ammo.projectile.do_hit_effects,
                did_hit: true,
                point_start: from,
                point_end: h.point,
                hit_position_world: h.point,
                hit_normal_world: h.normal,
                hit_entity: Some(x),
                ..Default::default()
            };
            distance = h.distance;
            crate::guns::attack::calculate_damage(&ammo.projectile, &mut info, Modifier::of(&f), 1.0);
            info.damage_types.scale_all(f.damage_scale * damage_modifier * f.turret_damage_scale);
            crate::npc::shots::process_hit(world, x, &ammo, info, true);
            if blocks_projectiles(world, Some(x)) {
                break;
            }
        }
        let seed = crate::rand::range_int(world, "BaseProjectile.ServerUse", 1, 100);
        forced_projectile_effect(world, w, &ammo.projectile_object, from, dir * velocity, seed, distance);
    }
}
