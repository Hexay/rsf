//! `Mortar` firing: the spread off its aim's pitch (`GetRandomFireOffset`), the launch speed that
//! lands the shell at the pitch's distance (`GetRequiredVelocity`), the shell's sideways curve,
//! the shot's condition loss and pitch recoil. Float expressions are evaluated wide and narrowed
//! at each store, as Mono does (`math::mathf`).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::checks::self_up;
use super::fire::{LAUNCH_OFFSET, fire_point, on_projectile_fired};
use super::reload::site;
use super::{Gun, hooks, pose};
use crate::combat::data::CombatData;
use crate::math::unity::{self as u, FORWARD, transform};
use crate::math::{curve, mathf};
use crate::probe::{self, Site};
use crate::truth::Prefabs;
use crate::vehicle::fire_projectile::fire_projectile;
use crate::weapons::data::ServerProjectileDef;

/// `Physics.gravity.y`.
const GRAVITY_Y: f32 = -9.81;
/// The `UnityEngine.Random` sites (RandTap pins).
const OFFSET_SITE: &str = "Mortar.GetRandomFireOffset";
const RECOIL_SITE: &str = "Mortar.ApplyServerPitchRecoil";

fn wide(v: f32) -> f64 {
    v as f64
}

/// `new Vector2(x, y).magnitude`
fn magnitude2(x: f32, y: f32) -> f32 {
    (wide(x) * wide(x) + wide(y) * wide(y)).sqrt() as f32
}

/// port: Mortar.GetAimingPitch
#[crate::probe::port(this = e)]
fn aiming_pitch(world: &World, e: Entity, gun: &Gun) -> f32 {
    if u::eq_v(gun.aim_dir, Vec3::ZERO) {
        return 0.0;
    }
    u::euler_angles(u::look_rotation(gun.aim_dir, self_up(world, e, gun))).x
}

/// port: Mortar.GetPitch01 — the aim's pitch within `pitchClamp`, 0..1.
#[crate::probe::hit]
fn pitch01(world: &World, e: Entity, gun: &Gun) -> f32 {
    let p = probe::call(world, "Mortar.GetPitch01", |w| pose::probe_site(w, e, vec![("this.aimDir", gun.aim_dir.into())]));
    let (lo, hi) = gun.def.fields.pitch_clamp;
    let v = mathf::clamp(mathf::delta_angle(0.0, aiming_pitch(world, e, gun)), lo, hi);
    probe::ret(p, mathf::inverse_lerp_exact(lo, hi, v))
}

/// port: Mortar.GetDesiredDistance
#[crate::probe::port(this = e)]
fn desired_distance(world: &World, e: Entity, gun: &Gun) -> f32 {
    let (near, far) = gun.def.fields.mortar.min_max_distance;
    mathf::lerp_exact(near, far, pitch01(world, e, gun))
}

/// port: Mortar.GetRandomFireOffset — `[sideways, along]` metres, two draws.
#[crate::probe::hit]
fn random_fire_offset(world: &mut World, e: Entity, gun: &Gun) -> [f32; 2] {
    let p = probe::call(world, "Mortar.GetRandomFireOffset", |w| pose::probe_site(w, e, vec![]));
    let t = pitch01(world, e, gun);
    let [n, xc, zc] = &gun.def.fields.mortar.randomness;
    let n = curve::evaluate(n, t);
    let x = crate::rand::range(world, OFFSET_SITE, 0.0 - n, n) * curve::evaluate(xc, t);
    let y = crate::rand::range(world, OFFSET_SITE, 0.0 - n, n) * curve::evaluate(zc, t);
    probe::ret(p, [x, y])
}

/// A projectile prefab's `ServerProjectile` (`mortar`: a `MortarServerProjectile`).
fn server_projectile(world: &World, prefab: u32) -> Option<ServerProjectileDef> {
    world.get_resource::<CombatData>()?.explosives.get(&prefab)?.server_projectile
}

fn prefab_id(world: &World, path: &str) -> Option<u32> {
    world.resource::<Prefabs>().id_of(path)
}

/// port: Mortar.GetProjectileDestination
#[crate::probe::port(this = e)]
fn destination(world: &World, e: Entity, gun: &Gun, offset: f32) -> Vec3 {
    let me = pose::self_chain(world, e, gun);
    let d = (wide(desired_distance(world, e, gun)) + wide(offset)) as f32;
    transform::world_position(&me) + pose::forward_of(&me) * d
}

/// port: Mortar.GetRequiredVelocity — the launch speed landing the `AmmoPrefab` shell at the
/// aim's distance plus `offset`, at least the shell's own speed along the fire point.
#[crate::probe::hit]
fn required_velocity(world: &World, e: Entity, gun: &Gun, (pos, fwd): (Vec3, Vec3), offset: f32) -> f32 {
    let p = probe::call(world, "Mortar.GetRequiredVelocity", |w| pose::probe_site(w, e, vec![("distanceOffset", offset.into())]));
    let sp = gun.def.fields.ammo_prefab.as_deref().and_then(|a| server_projectile(world, prefab_id(world, a)?));
    let (initial, gravity, own) = match sp {
        Some(sp) => (sp.initial_velocity, sp.gravity_modifier, (wide(sp.speed) + wide(u::dot_v(sp.initial_velocity, fwd))) as f32),
        None => (Vec3::ZERO, 1.0, 0.0),
    };
    let needed = calculate_desired_launch_velocity(world, pos, destination(world, e, gun, offset), fwd, initial, gravity);
    let r = if needed.is_finite() { mathf::max(0.0, mathf::max(own, needed)) } else { mathf::max(own, 0.0) };
    probe::ret(p, r)
}

/// port: Mortar.CalculateDesiredLaunchVelocity — the speed along `aim` (plus `initial`) whose
/// ballistic arc under `gravity_modifier` reaches `target`; 0 when none does.
#[crate::probe::hit]
pub fn calculate_desired_launch_velocity(
    world: &World,
    from: Vec3,
    target: Vec3,
    aim: Vec3,
    initial: Vec3,
    gravity_modifier: f32,
) -> f32 {
    let p = probe::call(world, "Mortar.CalculateDesiredLaunchVelocity", |_| Site {
        ent: None,
        user: None,
        v: vec![
            ("throwPos", from.into()),
            ("targetPos", target.into()),
            ("aimDir", aim.into()),
            ("initialVelocity", initial.into()),
            ("gravityModifier", gravity_modifier.into()),
        ],
    });
    probe::ret(p, launch_velocity(from, target, aim, initial, gravity_modifier))
}

fn launch_velocity(from: Vec3, target: Vec3, aim: Vec3, initial: Vec3, gravity_modifier: f32) -> f32 {
    let w = wide;
    let aim = u::normalized_v(aim);
    let d = target - from;
    let flat = magnitude2(d.x, d.z);
    let aim_flat = magnitude2(aim.x, aim.z);
    if flat <= mathf::EPSILON || aim_flat <= mathf::EPSILON {
        return 0.0;
    }
    let g = GRAVITY_Y * gravity_modifier;
    let along = u::dot_v(initial, aim);
    let side = initial - aim * along;
    let (ax, az) = (aim.x / aim_flat, aim.z / aim_flat);
    let side_flat = (w(side.x) * w(ax) + w(side.z) * w(az)) as f32;
    let slope = (w(aim.y) / w(aim_flat)) as f32;
    let a = (w(d.y) - w(flat) * w(slope)) as f32;
    let b = ((0.0 - w(flat)) * (w(side.y) - w(slope) * w(side_flat))) as f32;
    let c = (-0.5 * w(g) * w(flat) * w(flat)) as f32;
    let speed = if a.abs() <= mathf::EPSILON {
        if b.abs() <= mathf::EPSILON {
            return 0.0;
        }
        ((0.0 - w(c)) / w(b)) as f32
    } else {
        let disc = (w(b) * w(b) - 4.0 * w(a) * w(c)) as f32;
        if disc < 0.0 {
            return 0.0;
        }
        let root = w(disc).sqrt() as f32;
        let q = (-0.5 * (w(b) + w(mathf::sign(b)) * w(root))) as f32;
        let r1 = (w(q) / w(a)) as f32;
        let r2 = if q.abs() > mathf::EPSILON { (w(c) / w(q)) as f32 } else { f32::INFINITY };
        let mut s = f32::INFINITY;
        if r1 > 0.0 {
            s = r1;
        }
        if r2 > 0.0 && r2 < s {
            s = r2;
        }
        if !s.is_finite() {
            return 0.0;
        }
        s
    };
    ((w(speed) - w(side_flat)) / w(aim_flat)) as f32
}

/// port: Mortar.ApplyLateralCurve — the sideways `offset` reached over the flight to the aim's
/// distance, as a constant acceleration across the fire point's flat forward.
#[crate::probe::hit]
fn apply_lateral_curve(world: &mut World, e: Entity, gun: &Gun, shell: Entity, offset: f32, speed: f32, fwd: Vec3) {
    let _p = probe::call(world, "Mortar.ApplyLateralCurve", |w| {
        pose::probe_site(w, e, vec![("lateralOffset", offset.into()), ("forwardSpeed", speed.into())])
    });
    if offset.abs() <= mathf::EPSILON {
        return;
    }
    let dist = || desired_distance(world, e, gun);
    if let Some((accel, t)) = lateral_curve(fwd, offset, speed, dist) {
        crate::weapons::server_projectile::start_lateral_curve(world, shell, accel, t);
    }
}

/// `ApplyLateralCurve`'s acceleration and duration past its `offset` check (`distance` is read
/// only once the flat speed passes).
pub fn lateral_curve(fwd: Vec3, offset: f32, speed: f32, distance: impl FnOnce() -> f32) -> Option<(Vec3, f32)> {
    let flat_speed = (wide(speed) * wide(magnitude2(fwd.x, fwd.z))) as f32;
    if flat_speed <= mathf::EPSILON {
        return None;
    }
    let t = (wide(distance()) / wide(flat_speed)) as f32;
    if t <= mathf::EPSILON {
        return None;
    }
    let n = u::normalized_v(v3(fwd.x, 0.0, fwd.z));
    let w = wide;
    let side = v3(
        (w(1.0) * w(n.z) - w(0.0) * w(n.y)) as f32,
        (w(0.0) * w(n.x) - w(0.0) * w(n.z)) as f32,
        (w(0.0) * w(n.y) - w(1.0) * w(n.x)) as f32,
    );
    let accel = (2.0 * w(offset) / (w(t) * w(t))) as f32;
    Some((side * accel, t))
}

/// port: Mortar.Fire — the spread drawn, the launch speed for it, the loaded shell's projectile
/// fired from the fire point; then the shot's resets, the condition loss, the sideways curve.
#[crate::probe::hit]
pub(super) fn fire(world: &mut World, e: Entity, player: Entity) {
    let Some(gun) = world.get::<Gun>(e).cloned() else { return };
    let fp = fire_point(world, e, &gun);
    let _p = probe::call(world, "Mortar.Fire", |w| {
        site(w, e, Some(player), vec![("this.aimDir", gun.aim_dir.into()), ("this.FirePoint.position", fp.map(|f| f.0).into())])
    });
    let Some(fp) = fp else { return };
    let offset = random_fire_offset(world, e, &gun);
    let speed = required_velocity(world, e, &gun, fp, offset[1]);
    let shell = crate::guns::magazine::ammo_def(world, gun.magazine.ammo_type).and_then(|a| prefab_id(world, &a.projectile_object));
    let Some(prefab) = shell else { return };
    let Some(projectile) = fire_projectile(world, e, prefab, fp.0, fp.1, Some(player), LAUNCH_OFFSET, speed) else { return };
    on_projectile_fired(world, e, player);
    hurt_self(world, e, gun.def.fields.mortar.condition_loss_per_shot);
    if server_projectile(world, prefab).is_some_and(|sp| sp.mortar) {
        apply_lateral_curve(world, e, &gun, projectile, offset[0], speed, fp.1);
    }
}

/// `Hurt(amount, DamageType.Generic, null, useProtection: false)`.
fn hurt_self(world: &mut World, e: Entity, amount: f32) {
    use crate::combat::hit::HitInfo;
    let at = world.get::<Gun>(e).map_or(Vec3::ZERO, |g| pose::position(world, e, g, 0));
    let mut info = HitInfo::new_damage(None, e, crate::combat::damage::GENERIC, amount, at, Vec3::ZERO);
    info.use_protection = false;
    if let Some(dead) = crate::combat::structure::hurt(world, e, &mut info).killed(e) {
        crate::melee::on_died(world, dead, &info);
    }
}

/// port: Mortar.ApplyServerPitchRecoil — the aim's pitch lifted by a `shotPitchRecoilMinMax`
/// draw within `pitchClamp`, synced at once.
#[crate::probe::hit]
pub fn apply_server_pitch_recoil(world: &mut World, e: Entity) {
    let Some(gun) = world.get::<Gun>(e).cloned() else { return };
    let _p = probe::call(world, "Mortar.ApplyServerPitchRecoil", |w| pose::probe_site(w, e, vec![("this.aimDir", gun.aim_dir.into())]));
    let (lo, hi) = gun.def.fields.mortar.shot_pitch_recoil;
    let r = crate::rand::range(world, RECOIL_SITE, lo, hi);
    if r <= mathf::EPSILON {
        return;
    }
    let mut euler = u::euler_angles(u::look_rotation(gun.aim_dir, self_up(world, e, &gun)));
    let (pl, ph) = gun.def.fields.pitch_clamp;
    let mut x = mathf::clamp((wide(mathf::delta_angle(0.0, euler.x)) - wide(r)) as f32, pl, ph);
    if x < 0.0 {
        x += 360.0;
    }
    euler.x = x;
    let aim = u::rotate(u::euler(euler), FORWARD);
    if let Some(mut g) = world.get_mut::<Gun>(e) {
        g.aim_dir = aim;
    }
    hooks::send_aim_dir_immediate(world, e, true);
}
