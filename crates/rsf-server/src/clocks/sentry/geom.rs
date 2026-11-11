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

const BANDIT: Rig = Rig {
    pivot: v3(0.0, 0.825, 0.0),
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

/// The gun's world pose once `UpdateAiming` has converged on `aim` (`Mathx.Lerp` at speed 35
/// over a 0.03–0.05 s `ServerDo` step clamps to the goal): (pitch pivot, gun rotation).
fn gun(world: &World, e: Entity, rig: &Rig, aim: Vec3) -> (Vec3, Quat) {
    let root = position(world, e).unwrap_or_default();
    let rot = rotation_of(world, e);
    let total = unity::look_rotation(aim, Vec3::UP);
    let pivot = root + unity::rotate(rot, rig.pivot);
    let Some(pitch) = rig.pitch else {
        return (pivot, total);
    };
    let flat = v3(aim.x, 0.0, aim.z);
    let yaw = if flat == Vec3::ZERO { rot } else { unity::look_rotation(flat, Vec3::UP) };
    (pivot + unity::rotate(yaw, pitch), total)
}

/// port: NPCAutoTurret.GetCenterMuzzle — (position, forward).
#[crate::probe::hit]
pub fn center_muzzle(world: &World, e: Entity, rig: &Rig, aim: Vec3) -> (Vec3, Vec3) {
    let (pitch, q) = gun(world, e, rig, aim);
    (pitch + unity::rotate(q, rig.center), unity::rotate(q, unity::FORWARD))
}

/// `eyePos.position`.
pub fn eye(world: &World, e: Entity, rig: &Rig, aim: Vec3) -> Vec3 {
    match rig.eye {
        Eye::Gun(off) => {
            let (pitch, q) = gun(world, e, rig, aim);
            pitch + unity::rotate(q, off)
        }
        Eye::Root(off) => position(world, e).unwrap_or_default() + unity::rotate(rotation_of(world, e), off),
    }
}
