//! Mesh (class 43). Index and inline vertex bytes borrow from the object; streamed vertex bytes
//! come from the bundle's `.resS` node via [`Mesh::vertex_bytes`].

use super::Decode;
use super::common::{Aabb, StreamInfo};
use super::cursor::Cursor;
use super::mesh_parts::{BlendShapes, CompressedMesh, MeshLodInfo, SubMesh};
use super::vertex::{ChannelInfo, VertexLayout};
use crate::reader::bad;
use crate::serialized::CLASS_MESH;
use crate::unityfs::Bundle;
use std::borrow::Cow;
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexFormat {
    U16,
    U32,
}

impl IndexFormat {
    pub fn size(self) -> usize {
        match self {
            Self::U16 => 2,
            Self::U32 => 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mesh<'a> {
    pub name: Cow<'a, str>,
    pub submeshes: Vec<SubMesh>,
    pub shapes: BlendShapes<'a>,
    /// Per bone, element `eRC` (row R, column C) at index `R * 4 + C`, as named in the tree.
    pub bind_poses: Vec<[f32; 16]>,
    pub bone_name_hashes: Vec<u32>,
    pub root_bone_name_hash: u32,
    /// Per bone (min, max).
    pub bones_aabb: Vec<([f32; 3], [f32; 3])>,
    pub variable_bone_count_weights: Vec<u32>,
    pub mesh_compression: u8,
    pub is_readable: bool,
    pub keep_vertices: bool,
    pub keep_indices: bool,
    pub index_format: IndexFormat,
    pub index_buffer: &'a [u8],
    pub vertex_count: u32,
    /// Indexed by [`super::Attribute::index`].
    pub channels: Vec<ChannelInfo>,
    /// Inline vertex bytes; empty when streamed (see `stream`).
    pub vertex_data: &'a [u8],
    pub compressed: CompressedMesh<'a>,
    pub local_aabb: Aabb,
    pub mesh_usage_flags: i32,
    pub cooking_options: i32,
    pub baked_convex_collision_mesh: &'a [u8],
    pub baked_triangle_collision_mesh: &'a [u8],
    pub mesh_metrics: [f32; 2],
    pub stream: StreamInfo<'a>,
    pub lod_info: MeshLodInfo,
}

impl<'a> Mesh<'a> {
    pub fn layout(&self) -> io::Result<VertexLayout> {
        VertexLayout::new(&self.channels, self.vertex_count)
    }

    /// The vertex buffer: inline bytes, or the `.resS` range `stream` names.
    pub fn vertex_bytes<'b, B: AsRef<[u8]>>(
        &self,
        bundle: &'b Bundle<B>,
    ) -> io::Result<Cow<'b, [u8]>>
    where
        'a: 'b,
    {
        self.stream.resolve(bundle, self.vertex_data)
    }

    pub fn index_count(&self) -> usize {
        self.index_buffer.len() / self.index_format.size()
    }

    /// Index `i` of the whole buffer, widened; `None` past the end.
    pub fn index(&self, i: usize) -> Option<u32> {
        let b = self.index_buffer;
        match self.index_format {
            IndexFormat::U16 => b
                .get(i * 2..i * 2 + 2)
                .map(|s| u16::from_le_bytes([s[0], s[1]]) as u32),
            IndexFormat::U32 => b
                .get(i * 4..i * 4 + 4)
                .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])),
        }
    }

    /// A submesh's indices, `base_vertex` added.
    pub fn submesh_indices(&self, sub: &SubMesh) -> Vec<u32> {
        let first = sub.first_byte as usize / self.index_format.size();
        (first..first + sub.index_count as usize)
            .map_while(|i| self.index(i))
            .map(|i| i + sub.base_vertex)
            .collect()
    }
}

impl<'a> Decode<'a> for Mesh<'a> {
    const CLASS_ID: i32 = CLASS_MESH;
    const NAME: &'static str = "Mesh";
    const HASHES: &'static [u64] = &[0xe19e_58ba_72dc_830e];

    fn decode(c: &mut Cursor<'a>) -> io::Result<Self> {
        let name = c.string()?;
        let submeshes = c.vec(48, SubMesh::read)?;
        c.align()?;
        let shapes = BlendShapes::read(c)?;
        let bind_poses = c.vec(64, Cursor::floats::<16>)?;
        c.align()?;
        let bone_name_hashes = c.u32s()?;
        let root_bone_name_hash = c.u32()?;
        let bones_aabb = c.vec(24, |c| Ok((c.floats()?, c.floats()?)))?;
        c.align()?;
        let variable_bone_count_weights = c.u32s()?;
        let mesh_compression = c.u8()?;
        let is_readable = c.bool()?;
        let keep_vertices = c.bool()?;
        let keep_indices = c.bool()?;
        c.align()?;
        let index_format = match c.i32()? {
            0 => IndexFormat::U16,
            1 => IndexFormat::U32,
            other => return Err(bad(format!("unknown index format {other}"))),
        };
        let index_buffer = c.bytes()?;
        let vertex_count = c.u32()?;
        let channels = c.vec(4, |c| {
            Ok(ChannelInfo {
                stream: c.u8()?,
                offset: c.u8()?,
                format: c.u8()?,
                dimension: c.u8()?,
            })
        })?;
        c.align()?;
        let vertex_data = c.bytes()?;
        Ok(Self {
            name,
            submeshes,
            shapes,
            bind_poses,
            bone_name_hashes,
            root_bone_name_hash,
            bones_aabb,
            variable_bone_count_weights,
            mesh_compression,
            is_readable,
            keep_vertices,
            keep_indices,
            index_format,
            index_buffer,
            vertex_count,
            channels,
            vertex_data,
            compressed: CompressedMesh::read(c)?,
            local_aabb: Aabb::read(c)?,
            mesh_usage_flags: c.i32()?,
            cooking_options: c.i32()?,
            baked_convex_collision_mesh: c.bytes()?,
            baked_triangle_collision_mesh: c.bytes()?,
            mesh_metrics: {
                let m = c.floats()?;
                c.align()?;
                m
            },
            stream: StreamInfo::read(c)?,
            lod_info: MeshLodInfo::read(c)?,
        })
    }
}
