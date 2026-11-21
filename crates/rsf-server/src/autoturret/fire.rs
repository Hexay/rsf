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

/// port: AutoTurret.FireAttachedGun
#[crate::probe::hit]
pub fn fire_attached_gun(world: &mut World, e: Entity, b: &Brain, w: Entity, _target: Option<Entity>, damage_modifier: f32, speed_modifier: f32) {
    if !scan::is_online(world, e) || !super::spin::can_shoot(world, w) {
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

/// `ServerUse`'s `Invoke(ProcessHit, flight)` closures, on the gun: (due, ammo itemid, victim, hit).
#[derive(Component, Debug, Clone, Default)]
pub struct DelayedHits(Vec<(f32, i32, Entity, HitInfo)>);

/// `ServerUse`'s closure on lockstep's handler: one key per hit (`invoke_handler::invoke_closure`).
pub const PROCESS_HIT: &str = "BaseProjectile.ProcessHit";

/// The handler's pending closures on the gun: (seq, ammo itemid, victim, hit).
#[derive(Component, Debug, Clone, Default)]
pub struct ClosureHits(Vec<(u32, i32, Entity, HitInfo)>);

fn delay_hit(world: &mut World, w: Entity, flight: f32, ammo: i32, x: Entity, info: HitInfo) {
    if let Some(seq) = crate::entity::invoke_handler::invoke_closure(world, w, PROCESS_HIT, flight) {
        let mut q = world.get::<ClosureHits>(w).cloned().unwrap_or_default();
        q.0.push((seq, ammo, x, info));
        world.entity_mut(w).insert(q);
        return;
    }
    let due = world.resource::<crate::sim::SimTime>().seconds() + flight;
    let mut q = world.get::<DelayedHits>(w).cloned().unwrap_or_default();
    q.0.push((due, ammo, x, info));
    schedule_next(world, w, q);
}

/// The queue back on the gun, its one invoke at the earliest due hit.
fn schedule_next(world: &mut World, w: Entity, q: DelayedHits) {
    use crate::entity::invoke::{Invoke, schedule};
    let next = q.0.iter().map(|h| h.0).min_by(f32::total_cmp);
    world.entity_mut(w).insert(q);
    if let Some(at) = next {
        let delay = at - world.resource::<crate::sim::SimTime>().seconds();
        schedule(world, w, Invoke::DelayedHits, delay);
    }
}

/// port: BaseProjectile.ServerUse's delayed `ProcessHit`: dropped when the victim is gone (the gun
/// is, when this runs).
#[crate::probe::hit]
pub fn run_delayed_hits(world: &mut World, w: Entity) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let Some(mut q) = world.get::<DelayedHits>(w).cloned() else { return };
    let due: Vec<_> = q.0.iter().filter(|h| h.0 <= now).cloned().collect();
    q.0.retain(|h| h.0 > now);
    schedule_next(world, w, q);
    for (_, ammo, x, info) in due {
        land_hit(world, ammo, x, info);
    }
}

/// port: BaseProjectile.ServerUse's delayed `ProcessHit`, the handler's closure `seq` on gun `w`.
#[crate::probe::hit]
pub fn run_closure_hit(world: &mut World, w: Entity, seq: u32) {
    let Some(mut q) = world.get::<ClosureHits>(w).cloned() else { return };
    let Some(i) = q.0.iter().position(|h| h.0 == seq) else { return };
    let (_, ammo, x, info) = q.0.remove(i);
    world.entity_mut(w).insert(q);
    land_hit(world, ammo, x, info);
}

fn land_hit(world: &mut World, ammo: i32, x: Entity, info: HitInfo) {
    if let (Some(a), true) = (ammo_def(world, ammo), world.get_entity(x).is_ok()) {
        crate::npc::shots::process_hit(world, x, &a, info, true);
    }
}

/// port: BaseProjectile.ServerUse(HeldEntityServerUseParams) for a turret's gun: no shield,
/// `ColliderInfo` or NPC-faction filters; a hit whose flight passes 0.2 s lands later
/// ([`run_delayed_hits`]).
#[crate::probe::hit]
pub(crate) fn server_use(world: &mut World, turret: Entity, w: Entity, from: Vec3, fwd: Vec3, damage_modifier: f32, speed_modifier: f32) {
    if let Some(f) = weapon_fields(world, w) {
        super::spin::on_server_use(world, w, f.repeat_delay);
    }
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
    let cone = ammo.projectile_spread + f.get_aim_cone(burst, m.capacity, crate::guns::attachments::sight_aim_cone(world, w));
    for _ in 0..ammo.num_projectiles {
        let dir = crate::weapons::launcher::aim_cone_direction(world, cone, fwd);
        let mut distance = 0.0;
        for (h, ent) in trace_all(world, from, dir, RANGE, MASK) {
            if damage_modifier == 0.0 {
                break;
            }
            // HasEntityInParents: the turret, and a heli turret's helicopter
            let parent = |x: Entity| x == turret || crate::children::parent_of(world, turret) == Some(x);
            let Some(x) = ent.filter(|&x| x != w && !parent(x) && world.get_entity(x).is_ok()) else { continue };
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
            let flight = if velocity > 0.0 { h.distance / velocity } else { 0.0 };
            if flight > 0.2 {
                delay_hit(world, w, flight, m.ammo_type, x, info);
            } else {
                crate::npc::shots::process_hit(world, x, &ammo, info, true);
            }
            if blocks_projectiles(world, Some(x)) {
                break;
            }
        }
        let seed = crate::rand::range_int(world, "BaseProjectile.ServerUse", 1, 100);
        forced_projectile_effect(world, w, &ammo.projectile_object, from, dir * velocity, seed, distance);
    }
}
