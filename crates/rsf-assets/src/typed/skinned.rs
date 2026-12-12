//! SkinnedMeshRenderer (137) and Animator (95).

use super::Decode;
use super::common::Aabb;
use super::cursor::Cursor;
use super::scene::MeshRenderer;
use crate::object::AssetRef;
use crate::serialized::{CLASS_ANIMATOR, CLASS_SKINNEDMESHRENDERER};
use std::io;

#[derive(Debug, Clone, PartialEq)]
pub struct SkinnedMeshRenderer {
    /// The `Renderer` fields it shares with MeshRenderer (its vertex streams stay null).
    pub renderer: MeshRenderer,
    pub quality: i32,
    pub update_when_offscreen: bool,
    pub skinned_motion_vectors: bool,
    pub mesh: AssetRef,
    /// Transforms in the order of the mesh's bind poses and blend indices; null when missing.
    pub bones: Vec<AssetRef>,
    pub blend_shape_weights: Vec<f32>,
    pub root_bone: AssetRef,
    /// In the root bone's space.
    pub aabb: Aabb,
    pub dirty_aabb: bool,
}

impl<'a> Decode<'a> for SkinnedMeshRenderer {
    const CLASS_ID: i32 = CLASS_SKINNEDMESHRENDERER;
    const NAME: &'static str = "SkinnedMeshRenderer";
    const HASHES: &'static [u64] = &[0x1ce0_7711_2055_fa19];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let renderer = MeshRenderer::read_common(c)?;
        let quality = c.i32()?;
        let update_when_offscreen = c.bool()?;
        let skinned_motion_vectors = c.bool()?;
        c.align()?;
        let mesh = c.pptr()?;
        let bones = c.pptrs()?;
        let blend_shape_weights = c.f32s()?;
        Ok(Self {
            renderer,
            quality,
            update_when_offscreen,
            skinned_motion_vectors,
            mesh,
            bones,
            blend_shape_weights,
            root_bone: c.pptr()?,
            aabb: Aabb::read(c)?,
            dirty_aabb: {
                let b = c.bool()?;
                c.align()?;
                b
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Animator {
    pub game_object: AssetRef,
    pub enabled: bool,
    pub avatar: AssetRef,
    /// An AnimatorController (91) or AnimatorOverrideController (221).
    pub controller: AssetRef,
    /// 0 always animate, 1 cull update transforms, 2 cull completely.
    pub culling_mode: i32,
    pub update_mode: i32,
    pub apply_root_motion: bool,
    pub linear_velocity_blending: bool,
    pub stabilize_feet: bool,
    pub animate_physics: bool,
    pub has_transform_hierarchy: bool,
    pub allow_constant_clip_sampling_optimization: bool,
    pub keep_animator_state_on_disable: bool,
    pub write_default_values_on_disable: bool,
}

impl<'a> Decode<'a> for Animator {
    const CLASS_ID: i32 = CLASS_ANIMATOR;
    const NAME: &'static str = "Animator";
    const HASHES: &'static [u64] = &[0x5f2d_0ac7_ec6d_4e22];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let game_object = c.pptr()?;
        let enabled = c.bool()?;
        c.align()?;
        let (avatar, controller) = (c.pptr()?, c.pptr()?);
        let (culling_mode, update_mode) = (c.i32()?, c.i32()?);
        let mut b = [false; 8];
        for (i, v) in b.iter_mut().enumerate() {
            *v = c.bool()?;
            if i % 4 == 3 {
                c.align()?;
            }
        }
        let [arm, lvb, sf, ap, hth, acc, ks, wd] = b;
        Ok(Self {
            game_object,
            enabled,
            avatar,
            controller,
            culling_mode,
            update_mode,
            apply_root_motion: arm,
            linear_velocity_blending: lvb,
            stabilize_feet: sf,
            animate_physics: ap,
            has_transform_hierarchy: hth,
            allow_constant_clip_sampling_optimization: acc,
            keep_animator_state_on_disable: ks,
            write_default_values_on_disable: wd,
        })
    }
}
