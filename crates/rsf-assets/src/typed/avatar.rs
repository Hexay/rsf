//! Avatar (90): the compiled `AvatarConstant` (skeleton, poses, humanoid mapping), `m_TOS` and
//! the editor `HumanDescription`. Generic avatars leave `human`'s skeleton empty.

use super::Decode;
use super::common::{Xform, read_tos};
use super::cursor::Cursor;
use crate::serialized::CLASS_AVATAR;
use std::borrow::Cow;
use std::io;

#[derive(Debug, Clone, PartialEq)]
pub struct Avatar<'a> {
    pub name: Cow<'a, str>,
    pub avatar_size: u32,
    pub skeleton: Skeleton,
    pub skeleton_pose: Vec<Xform>,
    pub default_pose: Vec<Xform>,
    /// CRC32 of each skeleton node's own name.
    pub skeleton_name_ids: Vec<u32>,
    pub human: Human,
    pub human_skeleton_index: Vec<i32>,
    pub human_skeleton_reverse_index: Vec<i32>,
    pub root_motion_bone_index: i32,
    pub root_motion_bone_x: Xform,
    pub root_motion_skeleton: Skeleton,
    pub root_motion_skeleton_pose: Vec<Xform>,
    pub root_motion_skeleton_index: Vec<i32>,
    pub tos: Vec<(u32, Cow<'a, str>)>,
    pub description: HumanDescription<'a>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skeleton {
    /// (parent index or -1, axes index or -1).
    pub nodes: Vec<(i32, i32)>,
    /// CRC32 of each node's path relative to the Animator.
    pub ids: Vec<u32>,
    pub axes: Vec<Axes>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axes {
    pub pre_q: [f32; 4],
    pub post_q: [f32; 4],
    pub sgn: [f32; 3],
    pub limit_min: [f32; 3],
    pub limit_max: [f32; 3],
    pub length: f32,
    pub kind: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Human {
    pub root_x: Xform,
    pub skeleton: Skeleton,
    pub skeleton_pose: Vec<Xform>,
    pub left_hand: Vec<i32>,
    pub right_hand: Vec<i32>,
    /// Per HumanBodyBones entry (25), the human skeleton node or -1.
    pub bone_index: Vec<i32>,
    pub bone_mass: Vec<f32>,
    pub scale: f32,
    /// Arm, fore-arm, upper-leg, leg twist; arm, leg stretch; feet spacing.
    pub twist_stretch: [f32; 7],
    pub has_left_hand: bool,
    pub has_right_hand: bool,
    pub has_tdof: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HumanDescription<'a> {
    pub human: Vec<HumanBone<'a>>,
    pub skeleton: Vec<SkeletonBone<'a>>,
    /// Arm, fore-arm, upper-leg, leg twist; arm, leg stretch; feet spacing; global scale.
    pub settings: [f32; 8],
    pub root_motion_bone_name: Cow<'a, str>,
    pub has_translation_dof: bool,
    pub has_extra_root: bool,
    pub skeleton_has_parents: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HumanBone<'a> {
    pub bone_name: Cow<'a, str>,
    pub human_name: Cow<'a, str>,
    pub limit_min: [f32; 3],
    pub limit_max: [f32; 3],
    pub limit_value: [f32; 3],
    pub length: f32,
    pub modified: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkeletonBone<'a> {
    pub name: Cow<'a, str>,
    pub parent_name: Cow<'a, str>,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl Avatar<'_> {
    pub fn is_humanoid(&self) -> bool {
        !self.human.skeleton.nodes.is_empty()
    }
}

impl<'a> Decode<'a> for Avatar<'a> {
    const CLASS_ID: i32 = CLASS_AVATAR;
    const NAME: &'static str = "Avatar";
    const HASHES: &'static [u64] = &[0xeb6b_3d1f_2df8_8b0c];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let name = c.string()?;
        let avatar_size = c.u32()?;
        let skeleton = Skeleton::read(c)?;
        let skeleton_pose = poses(c)?;
        let default_pose = poses(c)?;
        let skeleton_name_ids = c.u32s()?;
        let human = Human::read(c)?;
        let human_skeleton_index = c.i32s()?;
        let human_skeleton_reverse_index = c.i32s()?;
        let root_motion_bone_index = c.i32()?;
        let root_motion_bone_x = Xform::read(c)?;
        let root_motion_skeleton = Skeleton::read(c)?;
        let root_motion_skeleton_pose = poses(c)?;
        let root_motion_skeleton_index = c.i32s()?;
        Ok(Self {
            name,
            avatar_size,
            skeleton,
            skeleton_pose,
            default_pose,
            skeleton_name_ids,
            human,
            human_skeleton_index,
            human_skeleton_reverse_index,
            root_motion_bone_index,
            root_motion_bone_x,
            root_motion_skeleton,
            root_motion_skeleton_pose,
            root_motion_skeleton_index,
            tos: read_tos(c)?,
            description: HumanDescription::read(c)?,
        })
    }
}

fn poses(c: &mut Cursor<'_>) -> io::Result<Vec<Xform>> {
    c.vec(40, Xform::read)
}

impl Skeleton {
    fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        Ok(Self {
            nodes: c.vec(8, |c| Ok((c.i32()?, c.i32()?)))?,
            ids: c.u32s()?,
            axes: c.vec(76, |c| {
                Ok(Axes {
                    pre_q: c.floats()?,
                    post_q: c.floats()?,
                    sgn: c.floats()?,
                    limit_min: c.floats()?,
                    limit_max: c.floats()?,
                    length: c.f32()?,
                    kind: c.u32()?,
                })
            })?,
        })
    }
}

impl Human {
    fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        let root_x = Xform::read(c)?;
        let skeleton = Skeleton::read(c)?;
        let skeleton_pose = poses(c)?;
        let left_hand = c.i32s()?;
        let right_hand = c.i32s()?;
        let bone_index = c.i32s()?;
        let bone_mass = c.f32s()?;
        let scale = c.f32()?;
        let twist_stretch = c.floats()?;
        let (has_left_hand, has_right_hand, has_tdof) = (c.bool()?, c.bool()?, c.bool()?);
        c.align()?;
        Ok(Self {
            root_x,
            skeleton,
            skeleton_pose,
            left_hand,
            right_hand,
            bone_index,
            bone_mass,
            scale,
            twist_stretch,
            has_left_hand,
            has_right_hand,
            has_tdof,
        })
    }
}

impl<'a> HumanDescription<'a> {
    fn read(c: &mut Cursor<'a>) -> io::Result<Self> {
        let human = c.vec(49, |c| {
            let bone = HumanBone {
                bone_name: c.string()?,
                human_name: c.string()?,
                limit_min: c.floats()?,
                limit_max: c.floats()?,
                limit_value: c.floats()?,
                length: c.f32()?,
                modified: c.bool()?,
            };
            c.align()?;
            Ok(bone)
        })?;
        c.align()?;
        let skeleton = c.vec(48, |c| {
            Ok(SkeletonBone {
                name: c.string()?,
                parent_name: c.string()?,
                position: c.floats()?,
                rotation: c.floats()?,
                scale: c.floats()?,
            })
        })?;
        c.align()?;
        let settings = c.floats()?;
        let root_motion_bone_name = c.string()?;
        let flags = [c.bool()?, c.bool()?, c.bool()?];
        c.align()?;
        Ok(Self {
            human,
            skeleton,
            settings,
            root_motion_bone_name,
            has_translation_dof: flags[0],
            has_extra_root: flags[1],
            skeleton_has_parents: flags[2],
        })
    }
}
