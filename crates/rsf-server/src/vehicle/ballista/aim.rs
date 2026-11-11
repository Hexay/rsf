//! Aiming: the rider's input turning `aimDir` (`UpdateManualAim`), and the gun's yaw and pitch
//! nodes following it each `ServerTick` (`RotateBallista`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use super::Gun;
use super::checks::{can_rotate_in_direction, move_mount_anchor, pitch_forward, self_up, try_rotate};
use super::pose::{self, UP, chain, entity_chain, forward_of, position, probe_site};
use crate::base::flags::{self, RESERVED4};
use crate::entity::player::buttons;
use crate::math::mathf;
use crate::math::unity::{self as u, FORWARD, transform};
use crate::probe;

/// `Mathx.Lerp`'s speed in RotateBallista.
const TURN_SPEED: f32 = 50.0;

/// port: BallistaGun.ClampPitch
#[crate::probe::hit]
fn clamp_pitch(world: &World, e: Entity, gun: &Gun, pitch: f32) -> f32 {
    let p = probe::call(world, "BallistaGun.ClampPitch", |w| probe_site(w, e, vec![("pitch", pitch.into())]));
    let f = &gun.def.fields;
    let c = mathf::clamp(mathf::delta_angle(0.0, pitch), f.pitch_clamp.0, f.pitch_clamp.1);
    probe::ret(p, if c < 0.0 { c + 360.0 } else { c })
}

/// port: BallistaGun.ClampYaw
#[crate::probe::hit]
fn clamp_yaw(world: &World, e: Entity, gun: &Gun, target: f32, parent: f32) -> f32 {
    let p = probe::call(world, "BallistaGun.ClampYaw", |w| {
        probe_site(w, e, vec![("targetYaw", target.into()), ("parentYaw", parent.into())])
    });
    let f = &gun.def.fields;
    probe::ret(p, parent + mathf::clamp(mathf::delta_angle(parent, target), f.yaw_clamp.0, f.yaw_clamp.1))
}

fn zero(v: Vec3) -> bool {
    u::eq_v(v, Vec3::ZERO)
}

/// `aimDir` in the frame the gun turns in (`isMountedOnVehicle`: its parent; `useVehicleParentYaw`:
/// its root parent, whose aimDir is already local), with that frame's chain; `None` when a
/// vehicle-mounted gun has no parent or there is no aim.
fn local_aim(world: &World, e: Entity, gun: &Gun) -> Option<(Vec3, Vec<transform::Local>)> {
    let f = &gun.def.fields;
    let parent = pose::parent(world, e);
    if (f.is_mounted_on_vehicle && parent.is_none()) || zero(gun.aim_dir) {
        return None;
    }
    let mut frame = parent.filter(|_| f.is_mounted_on_vehicle);
    if f.use_vehicle_parent_yaw {
        frame = Some(pose::root_parent(world, e)).filter(|&r| r != e);
    }
    let chain = frame.map_or_else(|| pose::self_chain(world, e, gun), |p| entity_chain(world, p));
    let v = if f.use_vehicle_parent_yaw && frame.is_some() {
        gun.aim_dir
    } else {
        transform::inverse_transform_direction(&chain, gun.aim_dir)
    };
    Some((v, chain))
}

/// port: BallistaGun.TryGetAppliedAimDir — the pitch node's local rotation for the aim.
#[crate::probe::hit]
fn applied_aim(world: &World, e: Entity, gun: &Gun) -> Option<Quat> {
    let (v, _) = local_aim(world, e, gun).filter(|(v, _)| !zero(*v))?;
    let pitch = clamp_pitch(world, e, gun, u::euler_angles(u::look_rotation(v, UP)).x);
    Some(u::euler(v3(pitch, 0.0, 0.0)))
}

/// port: BallistaGun.RotateBallista — yaw, then pitch, toward the aim at `Mathx.Lerp` speed 50;
/// a blocked rotation resets the aim to where the gun points.
#[crate::probe::hit]
pub fn rotate_ballista(world: &World, e: Entity, gun: &mut Gun, dt: f32) {
    let _probe = probe::call(world, "BallistaGun.RotateBallista", |w| {
        probe_site(w, e, vec![
            ("dt", dt.into()),
            ("this.aimDir", gun.aim_dir.into()),
            ("this.yawTransform.localRotation", gun.pose.local_rotation(&gun.def, gun.def.yaw).into()),
            ("this.pitchTransform.localRotation", gun.pose.local_rotation(&gun.def, gun.def.pitch).into()),
        ])
    });
    let Some((v, frame)) = local_aim(world, e, gun) else { return };
    if zero(v) {
        return;
    }
    let yaw = clamp_yaw(world, e, gun, u::euler_angles(u::look_rotation(v, UP)).y, 0.0);
    let local_pitch = applied_aim(world, e, gun);
    let target = u::mul(transform::world_rotation(&frame), u::euler(v3(0.0, yaw, 0.0)));
    let (yaw_node, pitch_node) = (gun.def.yaw, gun.def.pitch);
    let mut failed = false;
    let current = pose::rotation(world, e, gun, yaw_node);
    if !u::eq(current, target) {
        failed = !try_rotate(world, e, gun, yaw_node, u::mathx_lerp(current, target, TURN_SPEED, dt));
    }
    if let Some(lp) = local_pitch.filter(|&lp| !gun.def.fields.run_in_late_update && !u::eq(gun.pose.pitch, lp)) {
        let parent = gun.def.nodes.nodes[pitch_node].parent.unwrap_or(0);
        let parent_rot = transform::world_rotation(&chain(world, e, gun, parent));
        let target = u::mul(parent_rot, u::mathx_lerp(gun.pose.pitch, lp, TURN_SPEED, dt));
        failed |= !try_rotate(world, e, gun, pitch_node, target);
    }
    if failed {
        reset_aim(world, e, gun);
    }
}

/// port: BallistaGun.ResetAimToCurrentRotation
#[crate::probe::hit]
fn reset_aim(world: &World, e: Entity, gun: &mut Gun) {
    let _probe = probe::call(world, "BallistaGun.ResetAimToCurrentRotation", |w| {
        probe_site(w, e, vec![
            ("this.aimDir", gun.aim_dir.into()),
            ("this.pitchTransform.forward", pitch_forward(w, e, gun).into()),
        ])
    });
    gun.aim_dir = pitch_forward(world, e, gun);
    let root = pose::root_parent(world, e);
    if gun.def.fields.use_vehicle_parent_yaw && root != e {
        gun.aim_dir = transform::inverse_transform_direction(&entity_chain(world, root), gun.aim_dir);
    }
}

/// port: BallistaGun.UpdateManualAim — mouse and movement keys turn the aim (0.5° per unit,
/// 1.25° per key tick), the mount anchor's ground snap tilts it, clamped to the prefab's limits;
/// a reload of a `reloadPreventsAiming` gun holds it. Returns whether the aim changed.
#[crate::probe::hit]
pub fn update_manual_aim(world: &World, e: Entity, gun: &mut Gun, held: i32, mouse: Vec3) -> bool {
    let probe = probe::call(world, "BallistaGun.UpdateManualAim", |w| {
        probe_site(w, e, vec![
            ("inputState.current.buttons", held.into()),
            ("inputState.current.mouseDelta", mouse.into()),
            ("this.aimDir", gun.aim_dir.into()),
            ("this.mountAnchor.position", position(w, e, gun, gun.def.mount_anchor).into()),
            ("this.yawTransform.localRotation", gun.pose.local_rotation(&gun.def, gun.def.yaw).into()),
            ("this.pitchTransform.localRotation", gun.pose.local_rotation(&gun.def, gun.def.pitch).into()),
        ])
    });
    probe::ret(probe, manual_aim(world, e, gun, held, mouse))
}

fn manual_aim(world: &World, e: Entity, gun: &mut Gun, held: i32, mouse: Vec3) -> bool {
    let anchor = gun.def.mount_anchor;
    let y = position(world, e, gun, anchor).y;
    move_mount_anchor(world, e, gun);
    let dy = y - position(world, e, gun, anchor).y;
    let lift = if dy.abs() > 0.0001 { (0.0 - dy) * 50.0 } else { 0.0 };
    let f = &gun.def.fields;
    let mut pitch = (0.0 - mouse.y) * f.turn_sensivity;
    let mut yaw = mouse.x * f.turn_sensivity;
    let key = f.turn_sensivity * 2.5;
    let down = |b: i32| held & b == b;
    if down(buttons::LEFT) {
        yaw -= key;
    }
    if down(buttons::RIGHT) {
        yaw += key;
    }
    if down(buttons::BACKWARD) {
        pitch += key;
    }
    if down(buttons::FORWARD) {
        pitch += 0.0 - key;
    }
    pitch += lift;
    if !can_rotate_in_direction(world, e, gun, yaw > 0.0) {
        yaw = 0.0;
    }
    let up = self_up(world, e, gun);
    let base = u::euler_angles(u::look_rotation(gun.aim_dir, up));
    let mut euler = v3(base.x + pitch, base.y + yaw, base.z + 0.0);
    euler.x = clamp_pitch(world, e, gun, euler.x);
    let yaw_frame = match pose::parent(world, e).filter(|_| super::has_owner(world, e)) {
        Some(p) => entity_chain(world, p),
        None => chain(world, e, gun, gun.def.yaw),
    };
    let parent_yaw = u::euler_angles(u::look_rotation(forward_of(&yaw_frame), up)).y;
    euler.y = clamp_yaw(world, e, gun, euler.y, parent_yaw);
    let aim = u::rotate(u::euler(euler), FORWARD);
    let a = gun.aim_dir;
    let changed = !mathf::approximately(a.x, aim.x) || !mathf::approximately(a.y, aim.y) || !mathf::approximately(a.z, aim.z);
    if !(gun.def.fields.reload_prevents_aiming && flags::has(world, e, RESERVED4)) {
        gun.aim_dir = aim;
    }
    changed
}
