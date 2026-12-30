//! The player turret's gun: its rig (`autoturret_deployed.prefab`, build 26139947's bundles via
//! `rsf-assets-scan --prefab … --fields 20000`), `UpdateAiming` (Merged: `gun_pitch` sits on the
//! yaw axis), `GetCenterMuzzle`, `AngleToTarget`, `UpdateFacingToTarget` and `IdleTick`. The
//! server never moves the rig's transforms: `eyePos` (`WeaponAttachmentPoint`) stays put.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use super::Brain;
use crate::clocks::sentry::geom as sentry_geom;
use crate::entity::bounds::{position, rotation_of};
use crate::math::unity::transform::Local;
use crate::math::{mathf, unity};
use crate::metabolism::environment::water_factor;

/// `gun_yaw`'s local pose; `gun_pitch` is (0, 0.125, 0) under it, `WeaponAttachmentPoint` at
/// the pitch.
const YAW_POS: Vec3 = v3(0.0, 0.7, 0.0);
const YAW_ROT: Quat = sentry_geom::MERGED_ROT;
const PITCH_POS: Vec3 = v3(0.0, 0.125_000_18, 0.0);
/// `Physics.gravity.y`.
const GRAVITY: f32 = -9.81;

/// `toPitchFromRootOrYaw`'s position (the pitch pivot, root space).
fn pivot() -> Vec3 {
    YAW_POS + unity::rotate(YAW_ROT, PITCH_POS)
}

/// `socketTransform`'s chain (`WeaponAttachmentPoint`), root first: the turret, `sentry`, `sentry.yaw`,
/// `sentry.pitch` (unturned), the socket.
pub fn socket_chain(world: &World, e: Entity) -> Vec<Local> {
    let node = |position: Vec3, rotation: Quat| Local { position, rotation, scale: Vec3::ONE };
    vec![
        node(position(world, e).unwrap_or_default(), rotation_of(world, e)),
        node(Vec3::ZERO, Quat::IDENTITY),
        node(YAW_POS, YAW_ROT),
        node(PITCH_POS, Quat::IDENTITY),
        node(Vec3::ZERO, Quat::IDENTITY),
    ]
}

/// `eyePos.position` (the pitch pivot: the server's rig never turns).
pub fn eye(world: &World, e: Entity) -> Vec3 {
    position(world, e).unwrap_or_default() + unity::rotate(rotation_of(world, e), pivot())
}

/// `eyePos.position` of a player turret or a sentry (its gun converged on `aimDir`).
pub fn eye_of(world: &World, e: Entity, b: &Brain) -> Vec3 {
    match sentry_geom::rig(world, e) {
        Some(rig) => sentry_geom::eye(world, e, rig, sentry_gun(world, e, rig, b)),
        None => eye(world, e),
    }
}

/// A sentry's gun in the world.
pub fn sentry_gun(world: &World, e: Entity, rig: &sentry_geom::Rig, b: &Brain) -> Quat {
    let gun = if rig.merged() { Some(b.gun_ls) } else { b.gun_ws };
    sentry_geom::total(rig, rotation_of(world, e), gun, b.aim_dir)
}

/// port: AutoTurret.GetCenterMuzzle (Merged) — (position, forward).
#[crate::probe::hit]
pub fn center_muzzle(world: &World, e: Entity, b: &Brain) -> (Vec3, Vec3) {
    let q = unity::mul(unity::mul(rotation_of(world, e), YAW_ROT), b.gun_ls);
    (eye(world, e), unity::rotate(q, unity::FORWARD))
}

/// port: AutoTurret.AngleToTarget(Vector3,bool) — always 2D.
#[crate::probe::hit]
pub fn angle_to(world: &World, e: Entity, b: &Brain, at: Vec3) -> f32 {
    let (from, fwd) = center_muzzle(world, e, b);
    let flat = |v: Vec3| unity::normalized_v(v3(v.x, 0.0, v.z));
    unity::angle_v(flat(fwd), flat(at - from))
}

/// port: AutoTurret.UpdateAiming — Merged rig.
#[crate::probe::hit]
fn update_aiming(world: &World, e: Entity, b: &mut Brain, has_target: bool, dt: f32) {
    if let Some(rig) = sentry_geom::rig(world, e).filter(|r| !r.merged()) {
        sentry_geom::update_aiming(rig, rotation_of(world, e), &mut b.gun_ws, b.aim_dir, sentry_geom::aim_speed(has_target), dt);
        return;
    }
    if b.aim_dir == Vec3::ZERO {
        return;
    }
    let speed = match (super::is_being_controlled(b), has_target) {
        (true, _) => 5.0,
        (false, true) => 35.0,
        (false, false) => 15.0,
    };
    let q = unity::look_rotation(b.aim_dir, Vec3::UP);
    let want = unity::mul(unity::inverse(unity::mul(rotation_of(world, e), YAW_ROT)), q);
    if !unity::eq(b.gun_ls, want) {
        b.gun_ls = unity::mathx_lerp(b.gun_ls, want, speed, dt);
    }
}

/// port: AutoTurret.UpdateFacingToTarget (+ `UpdateAiming`)
#[crate::probe::hit]
pub fn update_facing_to_target(world: &mut World, e: Entity, b: &mut Brain, dt: f32) {
    let visible = super::scan::target_visible(world, e, b);
    if let Some(t) = b.target.filter(|&t| visible && !super::is_being_controlled(b) && world.get_entity(t).is_ok()) {
        let eye = eye_of(world, e, b);
        let mut at = crate::clocks::sentry::scan::aim_offset(world, t);
        if b.peek != 0 {
            at = at + unity::normalized_v(at - eye).cross(Vec3::UP) * crate::clocks::sentry::scan::VISIBILITY_OFFSETS[b.peek];
        }
        let mut dir = unity::normalized_v(at - eye);
        let gravity = b.weapon.ammo_gravity;
        if gravity != 0.0 {
            let lift = if crate::clocks::sentry::scan::base_player(world, t) { 0.2f32.max(mathf::clamp01(water_factor(world, t)) * 1.8) } else { 0.2 };
            at = position(world, t).unwrap_or_default() + Vec3::UP * lift;
            let angle = get_angle(eye, at, b.weapon.ammo_velocity, gravity);
            let flat = unity::normalized_v(v3(at.x, 0.0, at.z) - v3(eye.x, 0.0, eye.z));
            let q = unity::mul(unity::look_rotation(flat, Vec3::UP), unity::euler(v3(angle, 0.0, 0.0)));
            dir = unity::rotate(q, unity::FORWARD);
        }
        b.aim_dir = dir;
    }
    let has_target = super::scan::has_target(world, b);
    update_aiming(world, e, b, has_target, dt);
}

/// port: AutoTurret.GetAngle — the steeper of the two ballistic launch angles (degrees).
#[crate::probe::hit]
fn get_angle(from: Vec3, to: Vec3, velocity: f32, gravity_scale: f32) -> f32 {
    let g = GRAVITY * gravity_scale;
    let d = unity::magnitude(v3(from.x, 0.0, from.z) - v3(to.x, 0.0, to.z));
    let h = from.y - to.y;
    let v2 = mathf::pow(velocity, 2.0);
    let v4 = mathf::pow(velocity, 4.0);
    let root = (v4 - g * (g * mathf::pow(d, 2.0) + 2.0 * h * v2)).sqrt();
    let hi = ((v2 + root) / (g * d)).atan() * 57.295_78;
    let lo = ((v2 - root) / (g * d)).atan() * 57.295_78;
    match (hi.is_nan(), lo.is_nan()) {
        (true, true) => -45.0,
        (true, false) => lo,
        _ if hi > lo => hi,
        _ => lo,
    }
}

/// port: AutoTurret.OfflineTick
#[crate::probe::hit]
pub fn offline_tick(b: &mut Brain) {
    b.aim_dir = Vec3::UP;
}

/// port: AutoTurret.IdleTick — a new idle heading every 4–5 s (realtime), ±45° off the turret's
/// forward.
#[crate::probe::hit(vector = super::vector::idle_tick)]
pub fn idle_tick(world: &mut World, e: Entity, b: &mut Brain, dt: f32) {
    if let Some(w) = b.weapon.weapon.filter(|&w| world.get_entity(w).is_ok()) {
        super::spin::warmup_tick(world, w, false);
    }
    let now = super::realtime(world);
    if now > b.next_idle_aim {
        b.next_idle_aim = now + f64::from(crate::rand::range(world, "AutoTurret.IdleTick", 4.0, 5.0));
        let fwd = unity::rotate(rotation_of(world, e), unity::FORWARD);
        let q = unity::look_rotation(fwd, Vec3::UP);
        let q = unity::mul(q, unity::angle_axis(crate::rand::range(world, "AutoTurret.IdleTick", -45.0, 45.0), Vec3::UP));
        b.target_aim_dir = unity::rotate(q, unity::FORWARD);
    }
    if !super::scan::has_target(world, b) {
        b.aim_dir = unity::mathx_lerp_v(b.aim_dir, b.target_aim_dir, 2.0, dt);
    }
}
