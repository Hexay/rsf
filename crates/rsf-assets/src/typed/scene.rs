//! GameObject, Transform, MeshFilter, MeshRenderer.

use super::Decode;
use super::cursor::Cursor;
use crate::object::AssetRef;
use crate::serialized::{CLASS_GAMEOBJECT, CLASS_MESHFILTER, CLASS_MESHRENDERER, CLASS_TRANSFORM};
use std::borrow::Cow;
use std::io;

#[derive(Debug, Clone, PartialEq)]
pub struct GameObject<'a> {
    pub components: Vec<AssetRef>,
    pub layer: u32,
    pub name: Cow<'a, str>,
    pub tag: u16,
    pub is_active: bool,
}

impl<'a> Decode<'a> for GameObject<'a> {
    const CLASS_ID: i32 = CLASS_GAMEOBJECT;
    const NAME: &'static str = "GameObject";
    const HASHES: &'static [u64] = &[0x076f_db95_da07_ff43];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let components = c.pptrs()?;
        Ok(Self {
            components,
            layer: c.u32()?,
            name: c.string()?,
            tag: c.u16()?,
            is_active: c.bool()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transform {
    pub game_object: AssetRef,
    /// x, y, z, w.
    pub local_rotation: [f32; 4],
    pub local_position: [f32; 3],
    pub local_scale: [f32; 3],
    pub children: Vec<AssetRef>,
    pub father: AssetRef,
}

impl<'a> Decode<'a> for Transform {
    const CLASS_ID: i32 = CLASS_TRANSFORM;
    const NAME: &'static str = "Transform";
    const HASHES: &'static [u64] = &[0xfd23_20e2_1a52_b858];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let game_object = c.pptr()?;
        let local_rotation = c.floats()?;
        let local_position = c.floats()?;
        let local_scale = c.floats()?;
        c.align()?;
        Ok(Self {
            game_object,
            local_rotation,
            local_position,
            local_scale,
            children: c.pptrs()?,
            father: c.pptr()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshFilter {
    pub game_object: AssetRef,
    pub mesh: AssetRef,
}

impl<'a> Decode<'a> for MeshFilter {
    const CLASS_ID: i32 = CLASS_MESHFILTER;
    const NAME: &'static str = "MeshFilter";
    const HASHES: &'static [u64] = &[0xbe00_34fe_c45d_6b28];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        Ok(Self {
            game_object: c.pptr()?,
            mesh: c.pptr()?,
        })
    }
}

/// Field order follows the tree; the u8 flags are Unity's enums (`ShadowCastingMode`,
/// `LightProbeUsage`, `ReflectionProbeUsage`, `MotionVectorGenerationMode`, ...).
#[derive(Debug, Clone, PartialEq)]
pub struct MeshRenderer {
    pub game_object: AssetRef,
    /// Rust ships LOD renderers disabled and enables one at runtime.
    pub enabled: bool,
    pub cast_shadows: u8,
    pub receive_shadows: u8,
    pub dynamic_occludee: u8,
    pub static_shadow_caster: u8,
    pub motion_vectors: u8,
    pub light_probe_usage: u8,
    pub reflection_probe_usage: u8,
    pub ray_tracing_mode: u8,
    pub ray_trace_procedural: u8,
    pub ray_tracing_accel_struct_build_flags_override: u8,
    pub ray_tracing_accel_struct_build_flags: u8,
    pub small_mesh_culling: u8,
    pub force_mesh_lod: i16,
    pub mesh_lod_selection_bias: f32,
    pub rendering_layer_mask: u32,
    pub renderer_priority: i32,
    pub lightmap_index: u16,
    pub lightmap_index_dynamic: u16,
    pub lightmap_tiling_offset: [f32; 4],
    pub lightmap_tiling_offset_dynamic: [f32; 4],
    /// One per submesh; null slots are kept so indices line up.
    pub materials: Vec<AssetRef>,
    pub static_batch_first_submesh: u16,
    pub static_batch_submesh_count: u16,
    pub static_batch_root: AssetRef,
    pub probe_anchor: AssetRef,
    pub light_probe_volume_override: AssetRef,
    pub sorting_layer_id: i32,
    pub sorting_layer: i16,
    pub sorting_order: i16,
    pub mask_interaction: i32,
    /// Null on a SkinnedMeshRenderer, whose tree has neither stream.
    pub additional_vertex_streams: AssetRef,
    pub enlighten_vertex_stream: AssetRef,
}

impl<'a> Decode<'a> for MeshRenderer {
    const CLASS_ID: i32 = CLASS_MESHRENDERER;
    const NAME: &'static str = "MeshRenderer";
    const HASHES: &'static [u64] = &[0x3134_01c2_0c4c_cf7d];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let mut r = Self::read_common(c)?;
        r.additional_vertex_streams = c.pptr()?;
        r.enlighten_vertex_stream = c.pptr()?;
        Ok(r)
    }
}

impl MeshRenderer {
    /// The `Renderer` fields every renderer class starts with, through `m_MaskInteraction`.
    pub(crate) fn read_common(c: &mut Cursor<'_>) -> io::Result<Self> {
        let null = AssetRef {
            file_id: 0,
            path_id: 0,
        };
        let game_object = c.pptr()?;
        let enabled = c.bool()?;
        let mut flags = [0u8; 12];
        for f in &mut flags {
            *f = c.u8()?;
        }
        c.align()?;
        let force_mesh_lod = c.i16()?;
        c.align()?;
        let [cs, rs, docc, ssc, mv, lpu, rpu, rtm, rtp, rtfo, rtf, smc] = flags;
        Ok(Self {
            game_object,
            enabled,
            cast_shadows: cs,
            receive_shadows: rs,
            dynamic_occludee: docc,
            static_shadow_caster: ssc,
            motion_vectors: mv,
            light_probe_usage: lpu,
            reflection_probe_usage: rpu,
            ray_tracing_mode: rtm,
            ray_trace_procedural: rtp,
            ray_tracing_accel_struct_build_flags_override: rtfo,
            ray_tracing_accel_struct_build_flags: rtf,
            small_mesh_culling: smc,
            force_mesh_lod,
            mesh_lod_selection_bias: c.f32()?,
            rendering_layer_mask: c.u32()?,
            renderer_priority: c.i32()?,
            lightmap_index: c.u16()?,
            lightmap_index_dynamic: c.u16()?,
            lightmap_tiling_offset: c.floats()?,
            lightmap_tiling_offset_dynamic: c.floats()?,
            materials: c.pptrs()?,
            static_batch_first_submesh: c.u16()?,
            static_batch_submesh_count: c.u16()?,
            static_batch_root: c.pptr()?,
            probe_anchor: c.pptr()?,
            light_probe_volume_override: c.pptr()?,
            sorting_layer_id: c.i32()?,
            sorting_layer: c.i16()?,
            sorting_order: c.i16()?,
            mask_interaction: c.i32()?,
            additional_vertex_streams: null,
            enlighten_vertex_stream: null,
        })
    }
}
