//! Mesh (class 43). `m_Channels` describes the packed vertex streams (see `vertex`); vertex
//! bytes are inline in `m_VertexData.m_DataSize` or streamed to the `.resS` node; indices are
//! always inline.

use crate::object::Value;
use crate::reader::bad;
use crate::transform::xyz;
use crate::unityfs::Bundle;
use crate::vertex::{
    CHANNEL_NORMAL, CHANNEL_POSITION, CHANNEL_UV0, format_size, read_channels, read_component,
    stream_starts, stream_strides,
};
use std::borrow::Cow;
use std::io;

#[derive(Debug, Clone, Copy)]
pub struct SubMesh {
    /// Byte offset into the index buffer, not an index count.
    pub first_byte: u32,
    pub index_count: u32,
    pub base_vertex: u32,
    pub vertex_count: u32,
    /// 0 triangles, 1 quads, 2 lines, 3 line strip, 4 points.
    pub topology: i32,
}

#[derive(Debug, Clone)]
pub struct Mesh {
    pub name: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    /// Source index width; `SubMesh::first_byte` needs it to become an index.
    pub wide_indices: bool,
    pub submeshes: Vec<SubMesh>,
    pub centre: [f32; 3],
    pub extent: [f32; 3],
}

pub struct StreamRef {
    pub path: String,
    pub offset: u64,
    pub size: u32,
}

/// The `m_StreamData` reference, or None when vertex bytes are inline.
pub fn stream_ref(v: &Value<'_>) -> Option<StreamRef> {
    let path = v.path("m_StreamData.path").and_then(Value::as_str)?;
    if path.is_empty() {
        return None;
    }
    Some(StreamRef {
        path: path.to_string(),
        offset: v.path("m_StreamData.offset").and_then(Value::as_i64)? as u64,
        size: v.path("m_StreamData.size").and_then(Value::as_i64)? as u32,
    })
}

/// A mesh's vertex bytes: borrowed from the object when inline, else from the bundle's `.resS`.
pub fn vertex_bytes<'a, B: AsRef<[u8]>>(
    bundle: &'a Bundle<B>,
    v: &Value<'a>,
) -> io::Result<Cow<'a, [u8]>> {
    let Some(s) = stream_ref(v) else {
        return Ok(Cow::Borrowed(
            v.path("m_VertexData.m_DataSize")
                .and_then(Value::as_bytes)
                .unwrap_or(&[]),
        ));
    };
    bundle.stream_bytes(&s.path, s.offset, s.size as u64)
}

/// `vertex_data` is the inline blob or the bytes `stream_ref` points at.
pub fn parse(v: &Value<'_>, vertex_data: &[u8]) -> io::Result<Mesh> {
    if v.get("m_MeshCompression")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        != 0
    {
        return Err(bad(
            "mesh is compressed (m_CompressedMesh), which this reader does not decode",
        ));
    }
    let name = v
        .get("m_Name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let count = v
        .path("m_VertexData.m_VertexCount")
        .and_then(Value::as_i64)
        .unwrap_or(0) as usize;
    let channels = read_channels(v)?;
    let strides = stream_strides(&channels);
    let starts = stream_starts(&strides, count);

    let need = starts.last().copied().unwrap_or(0);
    if count > 0 && vertex_data.len() < need {
        return Err(bad(format!(
            "vertex data is {} bytes, layout needs {need}",
            vertex_data.len()
        )));
    }

    let fetch = |index: usize, dims: usize| -> Vec<[f32; 4]> {
        let Some(c) = channels.get(index).copied().filter(|c| c.dimension >= dims) else {
            return Vec::new();
        };
        (0..count)
            .map(|i| {
                let at = starts[c.stream] + i * strides[c.stream] + c.offset;
                let mut out = [0.0f32; 4];
                for (d, slot) in out.iter_mut().enumerate().take(c.dimension.min(4)) {
                    *slot = read_component(vertex_data, at + d * format_size(c.format), c.format);
                }
                out
            })
            .collect()
    };

    let positions = fetch(CHANNEL_POSITION, 3)
        .iter()
        .map(|v| [v[0], v[1], v[2]])
        .collect();
    let normals = fetch(CHANNEL_NORMAL, 3)
        .iter()
        .map(|v| [v[0], v[1], v[2]])
        .collect();
    let uvs = fetch(CHANNEL_UV0, 2).iter().map(|v| [v[0], v[1]]).collect();

    let wide = v.get("m_IndexFormat").and_then(Value::as_i64).unwrap_or(0) == 1;
    let raw = v
        .get("m_IndexBuffer")
        .and_then(Value::as_bytes)
        .unwrap_or(&[]);
    let indices = if wide {
        raw.as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect()
    } else {
        raw.as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c) as u32)
            .collect()
    };

    let submeshes = v
        .get("m_SubMeshes")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|s| {
            let int = |k: &str| s.get(k).and_then(Value::as_i64).unwrap_or(0);
            SubMesh {
                first_byte: int("firstByte") as u32,
                index_count: int("indexCount") as u32,
                base_vertex: int("baseVertex") as u32,
                vertex_count: int("vertexCount") as u32,
                topology: int("topology") as i32,
            }
        })
        .collect();

    Ok(Mesh {
        name,
        positions,
        normals,
        uvs,
        indices,
        wide_indices: wide,
        submeshes,
        centre: xyz(v.path("m_LocalAABB.m_Center")),
        extent: xyz(v.path("m_LocalAABB.m_Extent")),
    })
}

impl Mesh {
    /// One submesh's triangle indices, rebased onto this mesh's vertices. Quads are split;
    /// lines, strips and points yield nothing (none ship in this build).
    pub fn triangles(&self, sub: &SubMesh) -> Vec<u32> {
        let stride = if self.wide_indices { 4 } else { 2 };
        let first = sub.first_byte as usize / stride;
        let run = self
            .indices
            .iter()
            .skip(first)
            .take(sub.index_count as usize)
            .map(|i| i + sub.base_vertex);
        match sub.topology {
            0 => run.collect(),
            1 => run
                .collect::<Vec<_>>()
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]])
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Axis-aligned bounds of the decoded positions as (centre, extent), comparable to
    /// `m_LocalAABB`.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let first = *self.positions.first()?;
        let (mut lo, mut hi) = (first, first);
        for p in &self.positions {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        Some((
            std::array::from_fn(|a| (lo[a] + hi[a]) * 0.5),
            std::array::from_fn(|a| (hi[a] - lo[a]) * 0.5),
        ))
    }
}
