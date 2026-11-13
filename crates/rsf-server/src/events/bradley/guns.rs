//! The Bradley's guns (FixedUpdate's `DoWeapons`): the coax (`FireGun`, bursts on the main gun
//! target within 40 m), the cannon (`FireGunTest`: a `maincannonshell` ServerProjectile, bursts of
//! four) and the top turret (`FireGun` on the second target).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::data::BradleyData;
use super::path::distance;
use super::turret::{aim_point, world_position, world_rotation};
use super::{Bradley, time, wide};
use crate::combat::{damage, hit::HitInfo};
use crate::deployable::ctx::{self, Args};
use crate::math::unity::{FORWARD, dot_v, normalized_v, rotate};

/// `GamePhysics.TraceAll` mask of `FireGun`.
const FIRE_MASK: i32 = 1_220_225_809;

/// port: BradleyAPC.DoWeapons
#[crate::probe::hit]
pub fn do_weapons(world: &mut World, e: Entity, b: &mut Bradley) {
    let now = time(world);
    if let Some(t) = b.main_gun_target.filter(|&t| world.get_entity(t).is_ok()) {
        let to = normalized_v(aim_point(world, t) - world_position(world, b, "mainTurretEyePos"));
        if dot_v(b.aim, to) >= 0.99 {
            let visible = super::targets::visibility_test(world, e, b, t);
            let d = distance(crate::entity::bounds::position(world, t).unwrap_or_default(), b.pos);
            if now > b.next_coax_time && visible && d <= 40.0 {
                b.num_coax_bursted += 1;
                fire_gun(world, e, b, aim_point(world, t), 3.0, true);
                let d = world.resource::<BradleyData>();
                let (rate, burst) = (d.f("coaxFireRate", 0.05), d.i("coaxBurstLength", 15));
                b.next_coax_time = (wide(now) + wide(rate)) as f32;
                if b.num_coax_bursted >= burst {
                    b.next_coax_time = now + 1.0;
                    b.num_coax_bursted = 0;
                }
            }
            if d >= 10.0 && visible {
                fire_gun_test(world, e, b);
            }
        }
    }
    if b.targets.len() > 1 {
        let t = b.targets[1].entity;
        if world.get_entity(t).is_ok() && now > b.next_top_turret_time && super::targets::visibility_test(world, e, b, t) {
            fire_gun(world, e, b, aim_point(world, t), 3.0, false);
            let rate = world.resource::<BradleyData>().f("topTurretFireRate", 0.25);
            b.next_top_turret_time = (wide(now) + wide(rate)) as f32;
        }
    }
}

/// port: BradleyAPC.FireGun — from 0.25 m behind the muzzle, a cone draw, every hit up to the
/// first blocker damaged (`ApplyDamage`), `CLIENT_FireGun(isCoax, end)`.
#[crate::probe::hit]
fn fire_gun(world: &mut World, e: Entity, b: &Bradley, target: PVec3, cone: f32, coax: bool) {
    super::scientists::attacked_target(world, e);
    let field = if coax { "coaxMuzzle" } else { "topTurretMuzzle" };
    let fwd = rotate(world_rotation(world, b, field), FORWARD);
    let from = world_position(world, b, field) - fwd * 0.25;
    let dir = crate::weapons::launcher::aim_cone_direction(world, cone, normalized_v(target - from));
    let mut end = from + dir * 300.0;
    let me = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0);
    for (hit, owner) in crate::clocks::sentry::scan::trace_all(world, from, dir, 300.0, FIRE_MASK) {
        if owner.is_some_and(|o| o == e) || me.is_some_and(|m| hit.owner == m) || owner.is_some_and(|o| crate::events::is(world, o, "ScientistNPC")) {
            continue;
        }
        if let Some(x) = owner.filter(|&x| world.get::<crate::combat::hurt::Combat>(x).is_some() || world.get::<crate::entity::player::Player>(x).is_some()) {
            apply_damage(world, e, x, hit.point, dir);
        }
        if crate::clocks::sentry::scan::blocks_projectiles(world, owner) {
            end = hit.point;
            break;
        }
    }
    ctx::rpc_group(world, e, "CLIENT_FireGun", Args::new().bool(coax).vec3([end.x, end.y, end.z]));
}

/// port: BradleyAPC.ApplyDamage — `bulletDamage × Range(0.9, 1.1)` Bullet via `OnAttacked`, a
/// flesh impact on players and NPCs.
#[crate::probe::hit]
fn apply_damage(world: &mut World, e: Entity, target: Entity, point: PVec3, normal: PVec3) {
    let r = crate::rand::range(world, "BradleyAPC.ApplyDamage", 0.9, 1.1);
    let amount = (wide(world.resource::<BradleyData>().f("bulletDamage", 7.0)) * wide(r)) as f32;
    let from = crate::entity::bounds::position(world, e).unwrap_or_default();
    let mut info = HitInfo::new_damage(Some(e), target, damage::BULLET, amount, point, from);
    crate::melee::on_attacked(world, target, &mut info);
    if world.get::<crate::entity::player::Player>(target).is_some() || crate::npc::is(world, target) {
        let mut fx = HitInfo { hit_position_world: point, hit_normal_world: -normal, ..Default::default() };
        fx.hit_material = world.resource::<crate::truth::StringPool>().get("Flesh");
        crate::combat::effects::impact_effect(world, &fx, None);
    }
}

/// port: BradleyAPC.FireGunTest — every 0.25 s, five seconds after four; a 2° cone around the
/// muzzle, the recoil impulse (PhysX: pinned), the shell.
#[crate::probe::hit]
fn fire_gun_test(world: &mut World, e: Entity, b: &mut Bradley) {
    let now = time(world);
    if now < b.next_fire_time {
        return;
    }
    super::scientists::attacked_target(world, e);
    b.next_fire_time = now + 0.25;
    b.num_bursted += 1;
    if b.num_bursted >= 4 {
        b.next_fire_time = now + 5.0;
        b.num_bursted = 0;
    }
    let muzzle_rot = world_rotation(world, b, "CannonMuzzle");
    let dir = crate::weapons::launcher::aim_cone_direction(world, 2.0, rotate(muzzle_rot, FORWARD));
    let at = world_position(world, b, "CannonMuzzle");    let shell = world.resource::<BradleyData>().s("mainCannonProjectile");
    crate::weapons::launcher::launch(world, Some(e), &shell, at, dir, 1.0);
}
