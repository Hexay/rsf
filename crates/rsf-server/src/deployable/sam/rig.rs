//! The SAM's transforms from bones.json local poses (`local`/`parent`, BoneDump.cs): `eyePoint`
//! (under the root, fixed) and the tubes under `yaw` (rig_yaw) and `pitch` (turret_pitch_axle),
//! whose local rotations FixedUpdate writes.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use crate::math::unity::transform::{Local, world_position};
use crate::truth::bones::Tree;

const EYE: &str = "EyePos";
const YAW: &str = "rig_yaw";
const PITCH: &str = "turret_pitch_axle";

/// Root-first local chains (the entity root excluded) of the eye and each tube.
#[derive(Component, Debug, Clone)]
pub struct Rig {
    eye: Vec<(String, Local)>,
    tubes: Vec<Vec<(String, Local)>>,
    pub yaw_rest: Quat,
    pub pitch_rest: Quat,
}

fn chain(tree: &Tree, leaf: &str) -> Option<Vec<(String, Local)>> {
    let mut out = Vec::new();
    let mut at = Some(leaf.to_owned());
    while let Some(name) = at {
        let n = tree.0.get(&name)?;
        // the model root is the entity's own transform
        if n.parent.is_none() {
            break;
        }
        let l = n.local?;
        out.push((name, Local { position: l.pos, rotation: l.rot, scale: n.scale }));
        at = n.parent.clone();
    }
    out.reverse();
    Some(out)
}

/// The rig of `prefab`'s `eyePoint` and `tubes` (None: bones.json lacks local poses).
pub fn build(world: &mut World, prefab: u32, tubes: &[String]) -> Option<Rig> {
    let tree = crate::truth::bones::tree(world).0.get(&prefab)?.clone();
    let tubes: Option<Vec<_>> = tubes.iter().map(|t| chain(&tree, t)).collect();
    let rest = |name: &str| tree.0.get(name).and_then(|n| n.local).map(|l| l.rot);
    Some(Rig { eye: chain(&tree, EYE)?, tubes: tubes?, yaw_rest: rest(YAW)?, pitch_rest: rest(PITCH)? })
}

fn world_pos(root: &[Local], links: &[(String, Local)], yaw: Quat, pitch: Quat) -> Vec3 {
    let mut c = root.to_vec();
    c.extend(links.iter().map(|(name, l)| match name.as_str() {
        YAW => Local { rotation: yaw, ..*l },
        PITCH => Local { rotation: pitch, ..*l },
        _ => *l,
    }));
    world_position(&c)
}

impl Rig {
    /// `eyePoint.transform.position`.
    pub fn eye(&self, root: &[Local]) -> Vec3 {
        world_pos(root, &self.eye, self.yaw_rest, self.pitch_rest)
    }

    /// `tubes[i].position` with the yaw/pitch local rotations as they are.
    pub fn tube(&self, root: &[Local], i: usize, yaw: Quat, pitch: Quat) -> Option<Vec3> {
        Some(world_pos(root, self.tubes.get(i)?, yaw, pitch))
    }

    pub fn tube_count(&self) -> usize {
        self.tubes.len()
    }
}
