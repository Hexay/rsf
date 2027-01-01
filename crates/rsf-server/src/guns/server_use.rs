//! port: BaseProjectile.ServerUse — the one implementation for turrets, mounted guns and NPCs
//! (`held_port::server_use_with` dispatches here). A hit whose flight passes 0.2 s lands later
//! ([`run_delayed_hits`], or the handler's closure under lockstep).

use bevy_ecs::prelude::*;
use rsf_physics::v3;

use crate::clocks::sentry::scan::{blocks_projectiles, trace_all_r};
use crate::combat::hit::HitInfo;
use crate::entity::attack::{AttackCooldown, attack_time};
use crate::entity::held_port::{UseParams, UsePose};
use crate::guns::broadcast::{SIGNAL_ATTACK, forced_projectile_effect, signal_broadcast_with_fallback};
use crate::guns::magazine::{Magazine, ammo_def, modify_ammo_count, weapon_fields};
use crate::truth::Prefabs;

const MASK: i32 = 1_220_225_793;
const RANGE: f32 = 300.0;
/// `BaseEntity.Signal.DryFire`.
const SIGNAL_DRY_FIRE: i32 = 2;

/// `StartAttackCooldownRaw`.
fn start_cooldown_raw(world: &mut World, w: Entity, cooldown: f32) {
    let next_attack_time = attack_time(world) + cooldown;
    world.entity_mut(w).insert(AttackCooldown { next_attack_time });
}

/// port: BaseProjectile.GetAIAimcone — the owner's `GetAimConeScale` (HumanNPC's `aimConeScale`).
#[crate::probe::hit]
fn ai_aim_cone(world: &World, w: Entity, owner: Entity) -> f32 {
    let prefab = |e: Entity| world.get::<crate::entity::Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id));
    let ai = prefab(w).and_then(|p| p.fields.npc.ai_attack).map_or(0.0, |a| a.ai_aim_cone);
    // TODO(exact): 2.0 stands in for an owner without HumanNPC fields (NPCPlayer's is 1)
    ai * prefab(owner).and_then(|p| p.fields.npc.human).map_or(2.0, |h| h.aim_cone_scale)
}

fn npc_damage_scale(world: &World, w: Entity) -> f32 {
    world
        .get::<crate::entity::Networkable>(w)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)?.fields.npc.ai_attack)
        .map_or(1.0, |a| a.npc_damage_scale)
}

/// An NPC shooter's shot passes through NPCs: `IsNpc`, a `BaseCombatEntity`, not Horror, not a `BasePet`.
fn npc_passes_through(world: &World, x: Entity) -> bool {
    // TODO(exact): faction from truth (Horror = the scarecrows here), BasePet
    (crate::entity::hierarchy_port::is_npc(world, x) || is_gen2_npc(world, x)) && !crate::npc::is_scarecrow(world, x)
}

fn is_gen2_npc(world: &World, x: Entity) -> bool {
    crate::entity::trigger_subclass_port::prefab_is(world, x, "BaseNPC2")
}

/// port: BaseProjectile.ServerUse(HeldEntityServerUseParams)
/// TODO(exact): `ColliderInfo` `Shootable`, the shield's `RaycastAgainstColliders`, a mounted
/// NPC's `SetAimDirection`, `PointStart = MuzzlePoint.position`, `ProjectileVelocity`.
#[crate::probe::hit]
pub fn server_use(world: &mut World, w: Entity, p: &UseParams, pose: UsePose) {
    if crate::entity::attack::has_attack_cooldown(world, w) {
        return;
    }
    let owner = crate::entity::held_port::get_owner_player(world, w);
    let (Some(f), Some(m)) = (weapon_fields(world, w), world.get::<Magazine>(w).copied()) else { return };
    if m.contents <= 0 {
        signal_broadcast_with_fallback(world, w, SIGNAL_DRY_FIRE, 0, None, 0.0);
        start_cooldown_raw(world, w, 1.0);
        return;
    }
    modify_ammo_count(world, w, -1);
    let npc_owner = owner.filter(|&o| crate::entity::hierarchy_port::is_npc(world, o));
    let parent = crate::entity::held_port::parent(world, w);
    let gen2_owner = crate::entity::held_port::try_get_owner(world, w).is_some_and(|o| is_gen2_npc(world, o));
    let by_npc = npc_owner.is_some() || gen2_owner;
    start_cooldown_raw(world, w, f.repeat_delay);
    let eyes = owner.map(|o| pose.eyes.unwrap_or_else(|| (crate::entity::bounds::eyes_position(world, o), crate::combat::player::body_forward(world, o))));
    // TODO(exact): MuzzlePoint off a gun no mount poses (an owner's eyes stand in for its forward)
    let muzzle = pose.muzzle.or(eyes);
    let from = eyes.map(|e| e.0).or(muzzle.map(|m| m.0));
    let Some((from, mut fwd)) = p.origin_override.or(from.zip(muzzle.map(|m| m.1))) else { return };
    let Some(ammo) = ammo_def(world, m.ammo_type) else { return };
    let attack_fx = ammo.attack_effect_override.clone().or(f.attack_fx.clone());
    signal_broadcast_with_fallback(world, w, SIGNAL_ATTACK, 0, attack_fx.as_deref(), f.max_attack_effect_distance);
    let velocity = ammo.projectile_velocity * p.speed_modifier;
    let parent_is_player = parent.is_some_and(|x| crate::entity::hierarchy_port::to_player(world, x).is_some());
    // useOwnerForward. TODO(exact): false on a MountedWeapon's gun (not ported)
    if let Some((_, body_forward)) = eyes {
        fwd = body_forward;
    }
    let burst = f.is_burst_weapon && !crate::guns::fire::burst_disabled(&f, crate::deployable::ctx::flags(world, w));
    let aim_cone = f.get_aim_cone(burst, m.capacity, crate::guns::attachments::sight_aim_cone(world, w));
    let cone = ammo.projectile_spread + aim_cone + npc_owner.map_or(0.0, |o| ai_aim_cone(world, w, o));
    let radius = if p.use_bullet_thickness { f.projectile_thickness_override.unwrap_or(ammo.projectile.thickness) } else { 0.0 };
    let damage_scale = crate::guns::compound_bow::get_damage_scale(world, w, &f, false).unwrap_or(f.damage_scale);
    let scale = damage_scale * p.damage_modifier * if by_npc { npc_damage_scale(world, w) } else { f.turret_damage_scale };
    let mounted = owner.is_some_and(|o| crate::entity::player_flags::is_mounted(world, o));
    for _ in 0..ammo.num_projectiles {
        // a BaseNPC2's spread is its shooting component's: no cone, no draw
        let dir = if gen2_owner { fwd } else { crate::weapons::launcher::aim_cone_direction(world, cone, fwd) };
        let mut distance = 0.0;
        for (h, ent) in trace_all_r(world, from, dir, radius, RANGE, MASK) {
            if p.damage_modifier == 0.0 {
                break;
            }
            // TraceAll ignores the owner
            let Some(x) = ent.filter(|&x| Some(x) != owner && world.get_entity(x).is_ok()) else { continue };
            let own = x == w || (!parent_is_player && parent.is_some_and(|o| crate::children::has_entity_in_parents(world, o, x)));
            if own || (by_npc && npc_passes_through(world, x)) || !crate::entity::guards::visible_from(world, x, from, h.point, RANGE) {
                continue;
            }
            let initiator = owner.or(parent);
            let mut info = HitInfo {
                initiator,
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
            let modifier = crate::guns::attachments::projectile_modifier(world, w, &f);
            crate::guns::attack::calculate_damage(&ammo.projectile, &mut info, modifier, 1.0);
            info.damage_types.scale_all(scale);
            let flight = if velocity > 0.0 { h.distance / velocity } else { 0.0 };
            if flight > 0.2 {
                delay_hit(world, w, flight, m.ammo_type, x, info);
            } else {
                crate::npc::shots::process_hit(world, x, &ammo, info, true);
            }
            if world.get_entity(x).is_err() || blocks_projectiles(world, Some(x)) {
                break;
            }
        }
        let offset = if mounted { dir * 6.0 } else { v3(0.0, 0.0, 0.0) };
        let seed = crate::rand::range_int(world, "BaseProjectile.ServerUse", 1, 100);
        forced_projectile_effect(world, w, &ammo.projectile_object, from + offset, dir * velocity, seed, distance);
    }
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
