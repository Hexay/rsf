//! The Bradley's turrets: `DoWeaponAiming` (desired aim vectors, FixedUpdate), `LateUpdate` (per
//! frame: the main turret `RotateTowards`, the top turret `Lerp`, three `AimWeaponAt`s writing the
//! parts' local rotations). Part chains from bradley.json, with the parts' live local rotations.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::data::BradleyData;
use super::{Bradley, time};
use crate::entity::net_cached::with_query;
use crate::math::mathf::{clamp, clamp01, min};
use crate::math::unity::transform::{self, Local};
use crate::math::unity::{FORWARD, dot_v, euler, euler_angles, look_rotation, magnitude, normalized_v, rotate};

/// The dynamic parts, `Bradley::parts` order: (field, transform name).
const PARTS: [&str; 5] = ["mainTurret", "CannonPitch", "coaxPitch", "topTurretYaw", "topTurretPitch"];

pub fn part_rotation(d: &BradleyData, field: &str) -> Quat {
    d.chain(field).last().map_or(Quat::IDENTITY, |l| l.1.rotation)
}

/// `mainTurretEyePos.localPosition.y`.
pub fn eye_local_y(world: &World) -> f32 {
    world.resource::<BradleyData>().chain("mainTurretEyePos").last().map_or(0.0, |l| l.1.position.y)
}

/// The hull root plus `field`'s chain, each dynamic part at its live local rotation.
pub fn chain(world: &World, b: &Bradley, field: &str) -> Vec<Local> {
    let d = world.resource::<BradleyData>();
    let mut out = vec![Local { position: b.pos, rotation: b.rot, scale: PVec3::ONE }];
    for (name, l) in d.chain(field) {
        let mut l = *l;
        if let Some(i) = PARTS.iter().position(|p| d.name(p) == name) {
            l.rotation = b.parts[i];
        }
        out.push(l);
    }
    out
}

pub fn world_position(world: &World, b: &Bradley, field: &str) -> PVec3 {
    transform::world_position(&chain(world, b, field))
}

pub fn world_rotation(world: &World, b: &Bradley, field: &str) -> Quat {
    transform::world_rotation(&chain(world, b, field))
}

/// port: BradleyAPC.GetAimPoint — a player's eyes, else the centre.
pub fn aim_point(world: &World, e: Entity) -> PVec3 {
    if world.get::<crate::entity::player::Player>(e).is_some() {
        return crate::entity::bounds::eyes_position(world, e);
    }
    crate::entity::bounds::center_point(world, e)
}

/// port: BradleyAPC.DoWeaponAiming
#[crate::probe::hit]
pub fn do_weapon_aiming(world: &World, b: &mut Bradley) {
    if let Some(t) = b.main_gun_target.filter(|&t| world.get_entity(t).is_ok()) {
        b.desired_aim = normalized_v(aim_point(world, t) - world_position(world, b, "mainTurretEyePos"));
    }
    let now = time(world);
    let live = |i: usize| b.targets.get(i).filter(|t| world.get_entity(t.entity).is_ok() && super::targets::is_visible(t, now)).map(|t| t.entity);
    let top = if b.targets.len() > 1 { live(1).or_else(|| live(0)) } else { live(0) };
    b.desired_top_aim = match top {
        Some(t) => normalized_v(aim_point(world, t) - world_position(world, b, "topTurretEyePos")),
        None => rotate(b.rot, FORWARD),
    };
}

/// Each frame after `Update`: every Bradley's `LateUpdate` in net id order.
pub fn late_update(world: &mut World) {
    let mut all: Vec<(u64, Entity)> = with_query::<(Entity, &crate::entity::Networkable, &Bradley), (), _>(world, |q, w| q.iter(w).map(|(e, n, _)| (n.id.0, e)).collect());
    all.sort_unstable();
    for (_, e) in all {
        super::with_bradley(world, e, |world, b| {
            super::pins::take_late(world, e, b);
            late(world, b);
        });
        super::pins::write_pose(world, e);
    }
}

/// port: BradleyAPC.LateUpdate
#[crate::probe::hit]
fn late(world: &World, b: &mut Bradley) {
    let now = time(world);
    let dt = now - b.last_late_update;
    b.last_late_update = now;
    let step = (f64::from(std::f32::consts::PI * 2.0 / 3.0) * f64::from(dt)) as f32;
    b.aim = rotate_towards(b.aim, b.desired_aim, step, 0.0);
    let (yaw, pitch) = aim_weapon_at(world, b, "mainTurret", b.aim, -90.0, 90.0, 360.0);
    b.parts[0] = yaw;
    b.parts[2] = pitch;
    let (yaw, pitch) = aim_weapon_at(world, b, "mainTurret", b.aim, -90.0, 7.0, 360.0);
    b.parts[0] = yaw;
    b.parts[1] = pitch;
    let t = clamp01((f64::from(world.resource::<crate::sim::SimTime>().delta) * 5.0) as f32);
    let (a, d) = (b.top_aim, b.desired_top_aim);
    let lerp = |x: f32, y: f32| (f64::from(x) + (f64::from(y) - f64::from(x)) * f64::from(t)) as f32;
    b.top_aim = v3(lerp(a.x, d.x), lerp(a.y, d.y), lerp(a.z, d.z));
    let (yaw, pitch) = aim_weapon_at(world, b, "topTurretYaw", b.top_aim, -360.0, 360.0, 360.0);
    b.parts[3] = yaw;
    b.parts[4] = pitch;
}

/// port: BradleyAPC.AimWeaponAt — the yaw and pitch local rotations (`parentOverride` unused).
#[crate::probe::hit]
fn aim_weapon_at(world: &World, b: &Bradley, yaw_field: &str, dir: PVec3, min_pitch: f32, max_pitch: f32, max_yaw: f32) -> (Quat, Quat) {
    let c = chain(world, b, yaw_field);
    let local = transform::inverse_transform_direction(&c[..c.len() - 1], dir);
    let mut e = euler_angles(look_rotation(local, v3(0.0, 1.0, 0.0)));
    for x in [&mut e.x, &mut e.y, &mut e.z] {
        *x -= if *x > 180.0 { 360.0 } else { 0.0 };
    }
    let yaw = transform::store(euler(v3(0.0, clamp(e.y, -max_yaw, max_yaw), 0.0)));
    let pitch = transform::store(euler(v3(clamp(e.x, min_pitch, max_pitch), 0.0, 0.0)));
    (yaw, pitch)
}

/// port: Vector3.RotateTowards (UnityPlayer `RotateTowards`: axis-angle matrix from the normalized
/// cross; [inferred from Unity's reference source, not disassembled]).
#[crate::probe::hit]
pub fn rotate_towards(from: PVec3, to: PVec3, max_rad: f32, max_mag: f32) -> PVec3 {
    const EPS: f32 = 0.00001;
    let (lm, rm) = (magnitude(from), magnitude(to));
    if !(lm > EPS && rm > EPS) {
        return move_towards(from, to, max_mag);
    }
    let (ln, rn) = (from * (1.0 / lm), to * (1.0 / rm));
    let d = dot_v(ln, rn);
    if d > 1.0 - EPS {
        return move_towards(from, to, max_mag);
    }
    let angle = if d < -1.0 + EPS { max_rad } else { min(max_rad, d.acos()) };
    let axis = if d < -1.0 + EPS { ortho_normal(ln) } else { normalized_v(cross(ln, rn)) };
    let (s, c) = angle.sin_cos();
    let (x, y, z) = (axis.x, axis.y, axis.z);
    let k = 1.0 - c;
    let r = v3(
        (k * x * x + c) * ln.x + (k * x * y - s * z) * ln.y + (k * x * z + s * y) * ln.z,
        (k * x * y + s * z) * ln.x + (k * y * y + c) * ln.y + (k * y * z - s * x) * ln.z,
        (k * x * z - s * y) * ln.x + (k * y * z + s * x) * ln.y + (k * z * z + c) * ln.z,
    );
    let delta = rm - lm;
    let m = if delta > 0.0 { lm + delta.min(max_mag) } else { lm - (-delta).min(max_mag) };
    r * m
}

fn cross(a: PVec3, b: PVec3) -> PVec3 {
    v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}

fn ortho_normal(n: PVec3) -> PVec3 {
    if n.z.abs() > std::f32::consts::FRAC_1_SQRT_2 {
        let k = 1.0 / (n.y * n.y + n.z * n.z).sqrt();
        v3(0.0, -n.z * k, n.y * k)
    } else {
        let k = 1.0 / (n.x * n.x + n.y * n.y).sqrt();
        v3(-n.y * k, n.x * k, 0.0)
    }
}

fn move_towards(from: PVec3, to: PVec3, max: f32) -> PVec3 {
    let d = to - from;
    let sq = dot_v(d, d);
    if sq > max * max { from + d * (max / sq.sqrt()) } else { to }
}
