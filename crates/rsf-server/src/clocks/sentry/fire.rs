//! `AutoTurret.TargetTick` down its fallback-weapon branch (the sentries carry no attached gun):
//! `NPCAutoTurret.FireGun`, `AutoTurret.ApplyDamage`. The live sentries' brain
//! (`autoturret::tick`) shares `fire_gun` and `angle_to_target`.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::geom::{self, Rig};
use super::scan::{aim_offset, base_player, blocks_projectiles, object_visible, on_target_seen, trace_all};
use super::Sentry;
use crate::clocks::pins::Turret;
use crate::combat::hit::HitInfo;
use crate::combat::{damage, state};
use crate::deployable::ctx::{self, Args};
use crate::entity::bounds::position;
use crate::entity::player::{Player, flags};
use crate::math::unity;
use crate::rand;

/// `NPCAutoTurret.GetMaxAngleForEngagement`.
pub const MAX_ENGAGE_ANGLE: f32 = 15.0;
/// `AutoTurret.FireGun`'s trace.
const FIRE_MASK: i32 = 1_220_225_809;
const RANGE: f32 = 300.0;
/// `TargetTick`'s fallback-weapon refire.
pub const REFIRE: f32 = 0.115;

/// port: AutoTurret.AngleToTarget(BaseCombatEntity,bool) — always 2D.
#[crate::probe::hit]
pub fn angle_to_target(world: &World, e: Entity, rig: &Rig, gun: Quat, t: Entity) -> f32 {
    let (at, fwd) = geom::center_muzzle(world, e, rig, gun);
    let to = aim_offset(world, t);
    let flat = |v: Vec3| unity::normalized_v(Vec3 { y: 0.0, ..v });
    unity::angle_v(flat(fwd), flat(to - at))
}

/// port: AutoTurret.TargetTick
#[crate::probe::hit(vector = skip("replay stand-in: autoturret::tick owns the vectors"))]
pub fn target_tick(world: &mut World, e: Entity, rig: &Rig, st: &Turret, s: &mut Sentry, (now, real): (f32, f64)) {
    let _p = crate::probe::call(world, "AutoTurret.TargetTick", |w| crate::autoturret::probe_sites::target_tick(w, e, st.aim, !s.hidden, s.next_vis));
    let Some(t) = s.target else { return };
    let gun = s.gun(world, e, rig, st.aim);
    if real >= s.next_vis {
        s.next_vis = real + f64::from(rand::range(world, "AutoTurret.TargetTick", 0.2, 0.3));
        let seen = object_visible(world, e, rig, gun, t, s.peek);
        s.hidden = seen.is_none();
        if let Some(i) = seen {
            s.peek = i;
            on_target_seen(world, s, t, real);
        }
    }
    if now < s.next_shot || s.hidden || angle_to_target(world, e, rig, gun, t).abs() >= MAX_ENGAGE_ANGLE {
        return;
    }
    fire_gun(world, e, rig, gun, t, !s.hidden, &mut s.misses);
    s.next_shot = now + REFIRE;
}

/// port: NPCAutoTurret.FireGun — `AutoTurret.FireGun` from `muzzleRight`, then a blocked
/// sleeping target still takes 5 (`forceDamageBlockedSleepers`).
#[crate::probe::hit(vector = crate::autoturret::vector::fire_gun)]
pub fn fire_gun(world: &mut World, e: Entity, rig: &Rig, gun: Quat, t: Entity, visible: bool, misses: &mut u32) {
    let before = state::health(world, t);
    let pk = ctx::flags(world, e) & rsf_io::graph::RESERVED1 != 0;
    let (muzzle, fwd) = geom::center_muzzle(world, e, rig, gun);
    let from = muzzle - fwd * 0.25;
    let dir = crate::weapons::launcher::aim_cone_direction(world, rig.aim_cone, fwd);
    let mut end = from + dir * RANGE;
    let mut shot = dir;
    let mut hit_target = false;
    for (h, ent) in trace_all(world, from, dir, RANGE, FIRE_MASK) {
        if ent == Some(e) || (pk && ent.is_some_and(|x| x != t && base_player(world, x))) {
            continue;
        }
        if let Some(x) = ent.filter(|&x| world.get_entity(x).is_ok() && is_combat(world, x)) {
            apply_damage(world, e, t, x, h.point, dir);
            hit_target |= x == t;
        }
        if blocks_projectiles(world, ent) {
            end = h.point;
            shot = unity::normalized_v(end - from);
            break;
        }
    }
    *misses = if hit_target { 0 } else { *misses + 1 };
    if world.get_entity(t).is_ok() && visible && *misses > 2 {
        let at = position(world, t).unwrap_or_default() - shot * 0.25;
        apply_damage(world, e, t, t, at, shot);
        *misses = 0;
    }
    let name = world.resource::<crate::truth::StringPool>().get(rig.muzzle);
    ctx::rpc_group(world, e, "CLIENT_FireGun", Args::new().u32(name).vec3([end.x, end.y, end.z]));
    let sleeping = world.get::<Player>(t).is_some_and(|p| p.has(flags::SLEEPING));
    if sleeping && crate::math::mathf::approximately(before, state::health(world, t)) {
        let at = position(world, t).unwrap_or_default();
        let mut info = HitInfo::new_damage(None, t, damage::GENERIC, 5.0, at, Vec3::ZERO);
        crate::combat::player::hurt(world, t, &mut info);
    }
}

fn is_combat(world: &World, e: Entity) -> bool {
    world.get::<Player>(e).is_some() || world.get::<crate::combat::hurt::Combat>(e).is_some()
}

/// port: AutoTurret.ApplyDamage — its draw follows `FireGun`'s aim cone in vanilla's stream.
#[crate::probe::hit]
fn apply_damage(world: &mut World, e: Entity, target: Entity, x: Entity, at: Vec3, normal: Vec3) {
    let mut amount = 15.0 * rand::range_after_recorded(world, "AutoTurret.ApplyDamage", 0.9, 1.1);
    let player = base_player(world, x);
    if player && x != target {
        amount *= 0.5;
    }
    if x == target && ctx::flags(world, e) & rsf_io::graph::RESERVED1 != 0 {
        state::mark_hostile_for(world, x, 300.0);
    }
    let mut info = HitInfo::new_damage(Some(e), x, damage::BULLET, amount, at, Vec3::ZERO);
    crate::melee::on_attacked(world, x, &mut info);
    if player || crate::animal::is(world, x) {
        info.hit_normal_world = -normal;
        info.hit_material = world.resource::<crate::truth::StringPool>().get("Flesh");
        crate::combat::effects::impact_effect(world, &info, None);
    }
}
