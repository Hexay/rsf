//! The `NPCAutoTurret` prefabs' rig, root-relative, from build 26139947's bundles
//! (`rsf-assets-scan --prefab <path> --fields 3000`: `gun_yaw`, `gun_pitch`, `centerMuzzle`,
//! `eyePos`, `muzzleRight`, `sightRange`, `aimCone`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use crate::entity::bounds::{position, rotation_of};
use crate::entity::Networkable;
use crate::math::unity;

pub struct Rig {
    /// `gun_yaw` (Separate rigs) or `gun_pitch` (Merged: the pitch pivots in place).
    pub pivot: Vec3,
    /// Separate rigs: `gun_pitch` in the yaw's space.
    pub pitch: Option<Vec3>,
    /// `centerMuzzle` in the pitch's space (`toCenterMuzzleFromPitch`).
    pub center: Vec3,
    /// `eyePos`: in the pitch's space when it rides the gun, else root-relative.
    pub eye: Eye,
    pub sight_range: f32,
    pub aim_cone: f32,
    /// `muzzleRight.gameObject.name`: `CLIENT_FireGun`'s first argument.
    pub muzzle: &'static str,
}

pub enum Eye {
    Gun(Vec3),
    Root(Vec3),
}

impl Rig {
    pub fn merged(&self) -> bool {
        self.pitch.is_none()
    }
}

/// `gunAimInitialPitchOrTotalRot` of the Merged rigs (the bandit sentry's and `autoturret_deployed`'s `gun_yaw`).
pub const MERGED_ROT: Quat = Quat { x: 4.371_139e-8, y: -4.371_138_5e-8, z: 4.371_139_2e-8, w: 1.0 };

pub const BANDIT: Rig = Rig {
    pivot: v3(0.0, 0.7 + 0.125_000_18, 0.0),
    pitch: None,
    center: v3(0.0, 0.0, 0.0),
    eye: Eye::Gun(v3(0.0, 0.0, 0.0)),
    sight_range: 40.0,
    aim_cone: 4.0,
    muzzle: "barrel",
};

const SCIENTIST_YAW: Vec3 = v3(0.0, 1.014_684_1, 0.401_436_75);
const SCIENTIST_PITCH: Vec3 = v3(0.0, 0.567_561, -0.250_567_62);
const SCIENTIST_CENTER: Vec3 = v3(0.0, -0.050_946_504, 0.053_596_28);

const SCIENTIST: Rig = Rig {
    pivot: SCIENTIST_YAW,
    pitch: Some(SCIENTIST_PITCH),
    center: SCIENTIST_CENTER,
    eye: Eye::Gun(SCIENTIST_CENTER),
    sight_range: 100.0,
    aim_cone: 4.0,
    muzzle: "muzzle_flash_R",
};

const BARGE: Rig = Rig {
    pivot: SCIENTIST_YAW,
    pitch: Some(SCIENTIST_PITCH),
    center: SCIENTIST_CENTER,
    eye: Eye::Root(v3(0.0, 1.942, 0.494)),
    sight_range: 100.0,
    aim_cone: 4.0,
    muzzle: "muzzle_flash_R",
};

/// The rig of an `NPCAutoTurret` prefab; `None` for anything else (player turrets need power,
/// auth and an attached weapon, none ported).
pub fn rig(world: &World, e: Entity) -> Option<&'static Rig> {
    match world.get::<Networkable>(e)?.prefab_id {
        1_386_184_467 => Some(&BANDIT),
        324_270_742 => Some(&SCIENTIST),
        1_666_912_025 | 1_202_757_502 => Some(&BARGE),
        _ => None,
    }
}

/// A Merged rig's unturned pitch in the world.
pub fn merged_base(root: Quat) -> Quat {
    unity::mul(root, MERGED_ROT)
}

/// The gun's world rotation: `gun` is `gunAimTotalRotWS`, on Merged rigs the local
/// `gunAimPitchOrTotalRotLS`; converged on `aim` until `UpdateAiming` first runs (a replay starts
/// mid-session).
pub fn total(rig: &Rig, root: Quat, gun: Option<Quat>, aim: Vec3) -> Quat {
    match gun {
        None => unity::look_rotation(aim, Vec3::UP),
        Some(g) if rig.merged() => unity::mul(merged_base(root), g),
        Some(g) => g,
    }
}

/// port: AutoTurret.UpdateAiming — the gun turns toward `aim` only while further than Unity's
/// quaternion `==` tolerance (~0.16°), so it rests short of it (see docs/server/TURRETS.md).
#[crate::probe::hit]
pub fn update_aiming(rig: &Rig, root: Quat, gun: &mut Option<Quat>, aim: Vec3, speed: f32, dt: f32) {
    if aim == Vec3::ZERO {
        return;
    }
    let mut want = unity::look_rotation(aim, Vec3::UP);
    if rig.merged() {
        want = unity::mul(unity::inverse(merged_base(root)), want);
    }
    match *gun {
        None => *gun = Some(want),
        Some(g) if !unity::eq(g, want) => *gun = Some(unity::mathx_lerp(g, want, speed, dt)),
        Some(_) => {}
    }
}

/// `UpdateAiming`'s speed: 35 with a target, 15 idle (sentries are never controlled).
pub fn aim_speed(has_target: bool) -> f32 {
    if has_target { 35.0 } else { 15.0 }
}

/// The gun's world pose: (pitch pivot, pitch rotation). Separate rigs split the total into
/// `gunAimYawRotLS` / `gunAimPitchOrTotalRotLS` by its euler angles, dropping roll.
/// TODO(exact): `gunAimInitialYawRot` and the pitch's initial rotation taken as identity.
fn gun(world: &World, e: Entity, rig: &Rig, total: Quat) -> (Vec3, Quat) {
    let root = position(world, e).unwrap_or_default();
    let rot = rotation_of(world, e);
    let pivot = root + unity::rotate(rot, rig.pivot);
    let Some(pitch) = rig.pitch else {
        return (pivot, total);
    };
    let angles = unity::euler_angles(unity::mul(unity::inverse(rot), total));
    let yaw = unity::mul(rot, unity::euler(v3(0.0, angles.y, 0.0)));
    (pivot + unity::rotate(yaw, pitch), unity::mul(yaw, unity::euler(v3(angles.x, 0.0, 0.0))))
}

/// port: NPCAutoTurret.GetCenterMuzzle — (position, forward).
#[crate::probe::hit]
pub fn center_muzzle(world: &World, e: Entity, rig: &Rig, total: Quat) -> (Vec3, Vec3) {
    let (pitch, q) = gun(world, e, rig, total);
    (pitch + unity::rotate(q, rig.center), unity::rotate(q, unity::FORWARD))
}

/// `eyePos.position`.
pub fn eye(world: &World, e: Entity, rig: &Rig, total: Quat) -> Vec3 {
    match rig.eye {
        Eye::Gun(off) => {
            let (pitch, q) = gun(world, e, rig, total);
            pitch + unity::rotate(q, off)
        }
        Eye::Root(off) => position(world, e).unwrap_or_default() + unity::rotate(rotation_of(world, e), off),
    }
}
