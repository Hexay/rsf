//! The door guns (`HelicopterTurret` ×2, left then right) and `PatrolHelicopterAI.FireGun`: a gun
//! picks a visible target in its 80° side arc from the list, bursts 3 s every 7 s at 0.09 s a
//! shot, each a 300 m trace through a 2° cone from 2 m past the muzzle.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::data::{HeliData, Turret};
use super::flight::distance;
use super::targets::{hit_entity, live, trace};
use super::{Convars, PatrolHeli, realtime};
use crate::combat::{damage, hit::HitInfo};
use crate::deployable::ctx::{self, Args};
use crate::math::unity::{self, transform};

/// `HelicopterTurret.UpdateTargetVisibility`'s trace.
const VIS_MASK: i32 = 1_218_652_417;
/// `PatrolHelicopterAI.FireGun`'s trace.
const FIRE_MASK: i32 = 1_220_225_809;
const PICK: &str = "HelicopterTurret.UpdateTargetFromList";

/// One `HelicopterTurret`'s runtime fields.
#[derive(Debug, Clone, Copy)]
pub struct Gun {
    pub target: Option<Entity>,
    pub last_burst: f32,
    pub last_fire: f32,
    pub last_seen: f32,
    pub visible: bool,
}

impl Default for Gun {
    fn default() -> Self {
        Self { target: None, last_burst: f32::NEG_INFINITY, last_fire: f32::NEG_INFINITY, last_seen: f32::NEG_INFINITY, visible: false }
    }
}

fn turret(world: &World, left: bool) -> &Turret {
    &world.resource::<HeliData>().params.guns[usize::from(!left)]
}

/// `muzzleTransform.position`: its chain under the heli, the rotor pivot as animated.
pub fn muzzle(world: &World, h: &PatrolHeli, left: bool) -> PVec3 {
    transform::world_position(&super::anim::rotor_chain(h, &turret(world, left).muzzle))
}

/// port: HelicopterTurret.HasTarget (Unity's null: a destroyed target is none).
#[crate::probe::hit]
fn has_target(world: &World, g: &Gun) -> bool {
    g.target.is_some_and(|t| live(world, t))
}

/// port: HelicopterTurret.AngleToTarget — from the gun's side (`∓transform.right`).
#[crate::probe::hit]
fn angle_to_target(world: &World, h: &PatrolHeli, left: bool, t: Entity) -> f32 {
    let at = crate::entity::bounds::position(world, t).unwrap_or_default();
    let dir = unity::normalized_v(at - muzzle(world, h, left));
    let right = unity::rotate(h.rot, v3(1.0, 0.0, 0.0));
    unity::angle_v(if left { -right } else { right }, dir)
}

/// port: HelicopterTurret.InFiringArc
#[crate::probe::hit]
fn in_firing_arc(world: &mut World, e: Entity, h: &PatrolHeli, left: bool, t: Entity) -> bool {
    if let Some(answer) = crate::plugins::interact_hooks::heli_gun_can_target(world, e, left, t) {
        return answer;
    }
    angle_to_target(world, h, left, t) < 80.0
}

/// port: HelicopterTurret.UpdateTargetVisibility — eyes within range, in the arc and first on a
/// trace from 6 m past the muzzle.
#[crate::probe::hit]
fn update_target_visibility(world: &mut World, e: Entity, h: &PatrolHeli, g: &mut Gun, left: bool) {
    if !has_target(world, g) {
        return;
    }
    let Some(t) = g.target else { return };
    let at = if world.get::<crate::entity::player::Player>(t).is_some() || crate::npc::is(world, t) {
        crate::entity::bounds::eyes_position(world, t)
    } else {
        crate::entity::bounds::position(world, t).unwrap_or_default()
    };
    let m = muzzle(world, h, left);
    let num = distance(at, m);
    let dir = unity::normalized_v(at - m);
    let seen = num < turret(world, left).max_target_range
        && in_firing_arc(world, e, h, left, t)
        && trace(world, m + dir * 6.0, dir, num * 1.1, VIS_MASK).is_some_and(|hit| hit_entity(world, &hit) == Some(t));
    if seen {
        g.last_seen = realtime(world);
    }
    g.visible = seen;
}

/// port: HelicopterTurret.NeedsNewTarget
#[crate::probe::hit]
fn needs_new_target(world: &World, g: &Gun, left: bool) -> bool {
    !has_target(world, g) || (!g.visible && realtime(world) - g.last_seen > turret(world, left).lose_target_after)
}

/// port: HelicopterTurret.UpdateTargetFromList — from a random index, the first visible target
/// in the arc.
#[crate::probe::hit]
fn update_target_from_list(world: &mut World, e: Entity, h: &PatrolHeli, g: &mut Gun, left: bool) -> bool {
    let n = h.targets.len();
    let mut i = crate::rand::range_int(world, PICK, 0, n as i32) as usize;
    let now = realtime(world);
    for _ in 0..=n {
        let t = h.targets[i];
        if live(world, t.ply) && t.visible(now) && in_firing_arc(world, e, h, left, t.ply) {
            set_target(world, e, h, g, left, t.ply);
            return true;
        }
        i = (i + 1) % n;
    }
    false
}

/// port: HelicopterTurret.SetTarget
#[crate::probe::hit]
fn set_target(world: &mut World, e: Entity, h: &PatrolHeli, g: &mut Gun, left: bool, t: Entity) {
    if crate::plugins::interact_hooks::heli_gun_target(world, e, left, t) {
        return;
    }
    g.target = Some(t);
    update_target_visibility(world, e, h, g, left);
}

/// port: HelicopterTurret.TurretThink — bursts on `Time.time`.
#[crate::probe::hit]
fn turret_think(world: &mut World, e: Entity, h: &PatrolHeli, g: &mut Gun, left: bool) {
    let p = turret(world, left).clone();
    if has_target(world, g) && realtime(world) - g.last_seen > p.lose_target_after * 2.0 {
        g.target = None;
        g.visible = false;
    }
    if !has_target(world, g) {
        return;
    }
    let Some(t) = g.target else { return };
    let time = crate::determinism::start::time(world);
    let w = f64::from;
    if w(time) - w(g.last_burst) > w(p.burst_length) + w(p.time_between_bursts) && {
        update_target_visibility(world, e, h, g, left);
        g.visible
    } {
        g.last_burst = time;
    }
    if w(time) < w(g.last_burst) + w(p.burst_length) && w(time) - w(g.last_fire) >= w(p.fire_rate) && in_firing_arc(world, e, h, left, t) {
        g.last_fire = time;
        let at = crate::entity::bounds::position(world, t).unwrap_or_default() + v3(0.0, 0.25, 0.0);
        fire_gun(world, e, h, at, left);
    }
}

/// port: PatrolHelicopterAI.DoMachineGuns
#[crate::probe::hit]
pub fn do_machine_guns(world: &mut World, e: Entity, h: &mut PatrolHeli) {
    let mut guns = h.guns;
    if !h.targets.is_empty() {
        for (k, g) in guns.iter_mut().enumerate() {
            if needs_new_target(world, g, k == 0) {
                update_target_from_list(world, e, h, g, k == 0);
            }
        }
    }
    for (k, g) in guns.iter_mut().enumerate() {
        turret_think(world, e, h, g, k == 0);
    }
    h.guns = guns;
}

/// port: PatrolHelicopterAI.FireGun — `bulletDamage × bulletDamageScale` to what the shot hits
/// (not the heli), a flesh impact on a player; `FireGun(left, end)` to the network group.
#[crate::probe::hit]
fn fire_gun(world: &mut World, e: Entity, h: &PatrolHeli, target: PVec3, left: bool) {
    let c = *world.resource::<Convars>();
    if c.guns == 0 {
        return;
    }
    let mut from = muzzle(world, h, left);
    let dir = unity::normalized_v(target - from);
    from = from + dir * 2.0;
    let shot = crate::weapons::launcher::aim_cone_direction(world, c.bullet_accuracy, dir);
    let end = match trace(world, from, shot, 300.0, FIRE_MASK) {
        Some(hit) => {
            if let Some(x) = hit_entity(world, &hit).filter(|&x| x != e) {
                let amount = world.resource::<HeliData>().params.bullet_damage * c.bullet_damage_scale;
                let mut info = HitInfo::new_damage(Some(e), x, damage::BULLET, amount, hit.point, h.pos);
                crate::melee::on_attacked(world, x, &mut info);
                if world.get::<crate::entity::player::Player>(x).is_some() || crate::npc::is(world, x) {
                    let mut fx = HitInfo { hit_position_world: hit.point - shot * 0.25, hit_normal_world: -shot, ..Default::default() };
                    fx.hit_material = world.resource::<crate::truth::StringPool>().get("Flesh");
                    crate::combat::effects::impact_effect(world, &fx, None);
                }
            }
            hit.point
        }
        None => from + shot * 300.0,
    };
    ctx::rpc_group(world, e, "FireGun", Args::new().bool(left).vec3([end.x, end.y, end.z]));
}
