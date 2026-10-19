//! Mesh sub-structures: submeshes, blend shapes, the legacy compressed form, LOD ranges.

use super::common::Aabb;
use super::cursor::Cursor;
use std::borrow::Cow;
use std::io;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubMesh {
    /// Byte offset into the index buffer, not an index count.
    pub first_byte: u32,
    pub index_count: u32,
    /// 0 triangles, 2 quads, 3 lines, 4 line strip, 5 points (Unity `MeshTopology`).
    pub topology: i32,
    pub base_vertex: u32,
    pub first_vertex: u32,
    pub vertex_count: u32,
    pub local_aabb: Aabb,
}

impl SubMesh {
    pub(crate) fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        Ok(Self {
            first_byte: c.u32()?,
            index_count: c.u32()?,
            topology: c.i32()?,
            base_vertex: c.u32()?,
            first_vertex: c.u32()?,
            vertex_count: c.u32()?,
            local_aabb: Aabb::read(c)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlendShapeVertex {
    pub vertex: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 3],
    pub index: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshBlendShape {
    pub first_vertex: u32,
    pub vertex_count: u32,
    pub has_normals: bool,
    pub has_tangents: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BlendShapeChannel<'a> {
    pub name: Cow<'a, str>,
    pub name_hash: u32,
    pub frame_index: i32,
    pub frame_count: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BlendShapes<'a> {
    pub vertices: Vec<BlendShapeVertex>,
    pub shapes: Vec<MeshBlendShape>,
    pub channels: Vec<BlendShapeChannel<'a>>,
    pub full_weights: Vec<f32>,
}

impl<'a> BlendShapes<'a> {
    pub(crate) fn read(c: &mut Cursor<'a>) -> io::Result<Self> {
        let vertices = c.vec(40, |c| {
            Ok(BlendShapeVertex {
                vertex: c.floats()?,
                normal: c.floats()?,
                tangent: c.floats()?,
                index: c.u32()?,
            })
        })?;
        c.align()?;
        // Each 10-byte MeshBlendShape aligns after `hasTangents`.
        let shapes = c.vec(10, |c| {
            let s = MeshBlendShape {
                first_vertex: c.u32()?,
                vertex_count: c.u32()?,
                has_normals: c.bool()?,
                has_tangents: c.bool()?,
            };
            c.align()?;
            Ok(s)
        })?;
        c.align()?;
        let channels = c.vec(16, |c| {
            Ok(BlendShapeChannel {
                name: c.string()?,
                name_hash: c.u32()?,
                frame_index: c.i32()?,
                frame_count: c.i32()?,
            })
        })?;
        c.align()?;
        let full_weights = c.vec(4, Cursor::f32)?;
        c.align()?;
        Ok(Self {
            vertices,
            shapes,
            channels,
            full_weights,
        })
    }
}

/// `PackedBitVector`: `num_items` values of `bit_size` bits. Float vectors carry a
/// (range, start) dequantization pair; integer ones don't.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackedBitVector<'a> {
    pub num_items: u32,
    pub range_start: Option<(f32, f32)>,
    pub data: &'a [u8],
    pub bit_size: u8,
}

impl<'a> PackedBitVector<'a> {
    fn read(c: &mut Cursor<'a>, floats: bool) -> io::Result<Self> {
        let num_items = c.u32()?;
        let range_start = if floats {
            Some((c.f32()?, c.f32()?))
        } else {
            None
        };
        let data = c.bytes()?;
        let bit_size = c.u8()?;
        c.align()?;
        Ok(Self {
            num_items,
            range_start,
            data,
            bit_size,
        })
    }
}

/// `m_CompressedMesh`, populated only when `m_MeshCompression != 0`; read raw, not unpacked.
/// TODO: unpack (a few meshes in BuildPlayer-Prefabs.sharedAssets use it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompressedMesh<'a> {
    pub vertices: PackedBitVector<'a>,
    pub uv: PackedBitVector<'a>,
    pub normals: PackedBitVector<'a>,
    pub tangents: PackedBitVector<'a>,
    pub weights: PackedBitVector<'a>,
    pub normal_signs: PackedBitVector<'a>,
    pub tangent_signs: PackedBitVector<'a>,
    pub float_colors: PackedBitVector<'a>,
    pub bone_indices: PackedBitVector<'a>,
    pub triangles: PackedBitVector<'a>,
    pub uv_info: u32,
}

impl<'a> CompressedMesh<'a> {
    pub(crate) fn read(c: &mut Cursor<'a>) -> io::Result<Self> {
        Ok(Self {
            vertices: PackedBitVector::read(c, true)?,
            uv: PackedBitVector::read(c, true)?,
            normals: PackedBitVector::read(c, true)?,
            tangents: PackedBitVector::read(c, true)?,
            weights: PackedBitVector::read(c, false)?,
            normal_signs: PackedBitVector::read(c, false)?,
            tangent_signs: PackedBitVector::read(c, false)?,
            float_colors: PackedBitVector::read(c, true)?,
            bone_indices: PackedBitVector::read(c, false)?,
            triangles: PackedBitVector::read(c, false)?,
            uv_info: c.u32()?,
        })
    }
}

/// One index range of a submesh's LOD level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshLodRange {
    pub index_start: u32,
    pub index_count: u32,
}

/// `m_MeshLodInfo` (Unity 6 mesh LOD).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshLodInfo {
    pub lod_slope: f32,
    pub lod_bias: f32,
    pub num_levels: i32,
    /// Per submesh, its levels.
    pub submeshes: Vec<Vec<MeshLodRange>>,
}

impl MeshLodInfo {
    pub(crate) fn read(c: &mut Cursor<'_>) -> io::Result<Self> {
        let lod_slope = c.f32()?;
        let lod_bias = c.f32()?;
        let num_levels = c.i32()?;
        let submeshes = c.vec(4, |c| {
            let levels = c.vec(8, |c| {
                Ok(MeshLodRange {
                    index_start: c.u32()?,
                    index_count: c.u32()?,
                })
            })?;
            c.align()?;
            Ok(levels)
        })?;
        c.align()?;
        Ok(Self {
            lod_slope,
            lod_bias,
            num_levels,
            submeshes,
        })
    }
}
