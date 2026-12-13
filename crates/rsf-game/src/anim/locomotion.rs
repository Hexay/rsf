//! `NPCAnimController.Update` for Gen2 animals (animatorType 0), from
//! docs/archive/il2cpp/animal-animation.md §1: the instance root's speed (3D, over the frame) times
//! the prefab's `walkSpeedMultiplier` drives `walkSpeed`, the Reserved6 flag drives
//! `prowlWeight`; both through Unity's damped `SetFloat` (0.1 s).

use super::AnimatorPlayer;
use crate::net::agents::NetFlags;
use bevy::prelude::*;
use rsf_assets::anim::{Params, crc32};

pub const WALK_SPEED: u32 = crc32("walkSpeed");
const PROWL_WEIGHT: u32 = crc32("prowlWeight");
const DAMP_SECONDS: f32 = 0.1;
/// `BaseEntity.Flags.Reserved6`.
const PROWL_FLAG: i32 = 0x4000;

#[derive(Component, Debug, Clone, PartialEq)]
pub struct Locomotion {
    pub walk_speed_multiplier: f32,
    last: Option<Vec3>,
    walk_velocity: f32,
    prowl_velocity: f32,
}

impl Locomotion {
    pub fn new(walk_speed_multiplier: f32) -> Self {
        Self {
            walk_speed_multiplier,
            last: None,
            walk_velocity: 0.0,
            prowl_velocity: 0.0,
        }
    }
}

/// A zero target leaves a zero parameter alone and snaps a negative one to 0; otherwise damps.
fn damp_towards(params: &mut Params, id: u32, target: f32, vel: &mut f32, dt: f32) {
    let cur = params.float(id);
    if target == 0.0 && cur <= 0.0 {
        if cur < 0.0 {
            params.set_float(id, 0.0);
        }
        *vel = 0.0;
        return;
    }
    params.set_float(id, rsf_unity::mathf::smooth_damp(cur, target, vel, DAMP_SECONDS, f32::INFINITY, dt));
}

// TODO: vanilla damps with Time.smoothDeltaTime and runs every 0.2-0.3 s while off-screen.
pub fn drive_locomotion(
    time: Res<Time>,
    mut animals: Query<(&mut AnimatorPlayer, &mut Locomotion)>,
    roots: Query<(&GlobalTransform, Option<&NetFlags>)>,
) {
    let dt = time.delta_secs();
    for (mut p, mut l) in &mut animals {
        let Ok((root, flags)) = roots.get(p.root) else { continue };
        let pos = root.translation();
        let Some(last) = l.last.replace(pos) else { continue };
        let speed = if dt > 0.0 { (pos - last).length() / dt } else { 0.0 };
        let prowl = if flags.is_some_and(|f| f.0 & PROWL_FLAG != 0) { 1.0 } else { 0.0 };
        let l = &mut *l;
        let params = &mut p.anim.params;
        damp_towards(params, WALK_SPEED, l.walk_speed_multiplier * speed, &mut l.walk_velocity, dt);
        damp_towards(params, PROWL_WEIGHT, prowl, &mut l.prowl_velocity, dt);
    }
}
