//! AnimationClip (74), Mecanim form only: curve data lives in `m_MuscleClip.m_Clip`; the editor
//! curve vectors (legacy clips) must be empty. Sampling: `crate::anim`.

use super::Decode;
use super::common::{Aabb, Xform};
use super::cursor::Cursor;
use crate::object::AssetRef;
use crate::reader::bad;
use crate::serialized::CLASS_ANIMATIONCLIP;
use std::borrow::Cow;
use std::io;

#[derive(Debug, Clone, PartialEq)]
pub struct AnimationClip<'a> {
    pub name: Cow<'a, str>,
    pub legacy: bool,
    pub compressed: bool,
    pub use_high_quality_curve: bool,
    pub sample_rate: f32,
    pub wrap_mode: i32,
    pub bounds: Aabb,
    pub muscle_clip_size: u32,
    pub muscle: MuscleClip<'a>,
    /// One per animated property, consuming curves in order (Transform T 3, R 4, S 3, Euler 3).
    pub bindings: Vec<GenericBinding>,
    pub pptr_curve_mapping: Vec<AssetRef>,
    pub has_generic_root_transform: bool,
    pub has_motion_float_curves: bool,
    pub events: Vec<ClipEvent<'a>>,
}

/// `ClipMuscleConstant` without the humanoid delta pose and value-array tables.
#[derive(Debug, Clone, PartialEq)]
pub struct MuscleClip<'a> {
    pub start_x: Xform,
    pub stop_x: Xform,
    pub average_speed: [f32; 3],
    /// Little-endian u32 words: frames of `{time, key count, keys {curve, 4 coefficients}}`.
    pub streamed: &'a [u8],
    pub streamed_curve_count: u16,
    pub discrete_curve_count: u16,
    pub dense: DenseClip<'a>,
    /// Little-endian f32 per constant curve.
    pub constant: &'a [u8],
    pub start_time: f32,
    pub stop_time: f32,
    pub orientation_offset_y: f32,
    pub level: f32,
    pub cycle_offset: f32,
    pub average_angular_speed: f32,
    pub mirror: bool,
    pub loop_time: bool,
    pub loop_blend: bool,
    pub loop_blend_orientation: bool,
    pub loop_blend_position_y: bool,
    pub loop_blend_position_xz: bool,
    pub start_at_origin: bool,
    pub keep_original_orientation: bool,
    pub keep_original_position_y: bool,
    pub keep_original_position_xz: bool,
    pub height_from_feet: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DenseClip<'a> {
    pub frame_count: i32,
    /// Filled in every clip; only a non-zero curve count means there is dense data.
    pub curve_count: u32,
    pub sample_rate: f32,
    pub begin_time: f32,
    /// Little-endian f32, frame-major: `frame * curve_count + curve`.
    pub samples: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenericBinding {
    /// CRC32 of the transform path relative to the Animator's GameObject.
    pub path: u32,
    /// Transform: 1 position, 2 rotation, 3 scale, 4 Euler; else a property hash.
    pub attribute: u32,
    pub script: AssetRef,
    /// Unity class id of the bound component (4 Transform, 95 Animator muscles, ...).
    pub type_id: i32,
    pub custom_type: u8,
    pub is_pptr_curve: u8,
    pub is_int_curve: u8,
    pub is_serialize_reference_curve: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipEvent<'a> {
    pub time: f32,
    pub function_name: Cow<'a, str>,
    pub data: Cow<'a, str>,
    pub object_parameter: AssetRef,
    pub float_parameter: f32,
    pub int_parameter: i32,
    pub message_options: i32,
}

impl<'a> Decode<'a> for AnimationClip<'a> {
    const CLASS_ID: i32 = CLASS_ANIMATIONCLIP;
    const NAME: &'static str = "AnimationClip";
    const HASHES: &'static [u64] = &[0xdb66_306e_740d_4302];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let name = c.string()?;
        let (legacy, compressed, use_high_quality_curve) = (c.bool()?, c.bool()?, c.bool()?);
        c.align()?;
        for what in ["rotation", "compressed rotation", "euler", "position", "scale", "float"] {
            if c.i32()? != 0 {
                return Err(bad(format!("{what} editor curves (legacy clip) not supported")));
            }
        }
        if c.i32()? != 0 {
            return Err(bad("pptr editor curves (legacy clip) not supported"));
        }
        let sample_rate = c.f32()?;
        let wrap_mode = c.i32()?;
        let bounds = Aabb::read(c)?;
        let muscle_clip_size = c.u32()?;
        let muscle = MuscleClip::read(c)?;
        let bindings = c.vec(28, GenericBinding::read)?;
        c.align()?;
        let pptr_curve_mapping = c.pptrs()?;
        let has_generic_root_transform = c.bool()?;
        let has_motion_float_curves = c.bool()?;
        c.align()?;
        let events = c.vec(32, ClipEvent::read)?;
        c.align()?;
        Ok(Self {
            name,
            legacy,
            compressed,
            use_high_quality_curve,
            sample_rate,
            wrap_mode,
            bounds,
            muscle_clip_size,
            muscle,
            bindings,
            pptr_curve_mapping,
            has_generic_root_transform,
            has_motion_float_curves,
            events,
        })
    }
}

/// `HumanPose`, read past: humanoid retargeting is not implemented.
fn skip_human_pose(c: &mut Cursor<'_>) -> io::Result<()> {
    Xform::read(c)?;
    c.floats::<7>()?;
    c.raw(64)?;
    for _ in 0..2 {
        Xform::read(c)?;
        c.raw(4)?;
        c.floats::<4>()?;
    }
    c.raw(4)?;
    c.raw(12)?;
    Ok(())
}

impl<'a> MuscleClip<'a> {
    fn read(c: &mut Cursor<'a>) -> io::Result<Self> {
        skip_human_pose(c)?;
        let start_x = Xform::read(c)?;
        let stop_x = Xform::read(c)?;
        Xform::read(c)?;
        Xform::read(c)?;
        let average_speed = c.floats()?;
        let streamed = c.raw(4)?;
        let (streamed_curve_count, discrete_curve_count) = (c.u16()?, c.u16()?);
        let dense = DenseClip {
            frame_count: c.i32()?,
            curve_count: c.u32()?,
            sample_rate: c.f32()?,
            begin_time: c.f32()?,
            samples: c.raw(4)?,
        };
        let constant = c.raw(4)?;
        let [start_time, stop_time, orientation_offset_y, level, cycle_offset, aas] =
            c.floats()?;
        c.raw(4)?;
        c.raw(8)?;
        c.raw(4)?;
        let mut b = [false; 11];
        for v in &mut b {
            *v = c.bool()?;
        }
        c.align()?;
        let [mirror, lt, lb, lbo, lby, lbxz, sao, koo, koy, koxz, hff] = b;
        Ok(Self {
            start_x,
            stop_x,
            average_speed,
            streamed,
            streamed_curve_count,
            discrete_curve_count,
            dense,
            constant,
            start_time,
            stop_time,
            orientation_offset_y,
            level,
            cycle_offset,
            average_angular_speed: aas,
            mirror,
            loop_time: lt,
            loop_blend: lb,
            loop_blend_orientation: lbo,
            loop_blend_position_y: lby,
            loop_blend_position_xz: lbxz,
            start_at_origin: sao,
            keep_original_orientation: koo,
            keep_original_position_y: koy,
            keep_original_position_xz: koxz,
            height_from_feet: hff,
        })
    }
}

impl GenericBinding {
    fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        Ok(Self {
            path: c.u32()?,
            attribute: c.u32()?,
            script: c.pptr()?,
            type_id: c.i32()?,
            custom_type: c.u8()?,
            is_pptr_curve: c.u8()?,
            is_int_curve: c.u8()?,
            is_serialize_reference_curve: c.u8()?,
        })
    }
}

impl<'a> ClipEvent<'a> {
    fn read(c: &mut Cursor<'a>) -> io::Result<Self> {
        Ok(Self {
            time: c.f32()?,
            function_name: c.string()?,
            data: c.string()?,
            object_parameter: c.pptr()?,
            float_parameter: c.f32()?,
            int_parameter: c.i32()?,
            message_options: c.i32()?,
        })
    }
}
