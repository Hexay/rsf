//! A translated vertex stage's inputs fed from a Bevy mesh's vertex buffer.

use super::skin::streams as skin_streams;
use super::streams::{Stream, stream};
use crate::material::vertex::{ATTRIBUTE_UNITY_TANGENT, ATTRIBUTE_UV_2, ATTRIBUTE_UV_3};
use bevy::mesh::{Mesh, MeshVertexAttributeId, MeshVertexBufferLayoutRef};
use rsf_shader_xlate::Stage;
use rsf_shader_xlate::gpu::{VertexFeed, wgpu};
use rsf_shader_xlate::interface::Semantic;

type Element = Box<dyn Fn(&Semantic) -> Option<(u64, wgpu::VertexFormat)> + Send + Sync>;

pub struct Feed {
    stride: u64,
    element: Element,
}

impl Feed {
    pub fn as_feed(&self) -> VertexFeed<'_> {
        VertexFeed {
            stride: self.stride,
            element: &*self.element,
        }
    }
}

/// The finished vertices of the skinning pre-pass (`skin::streams`).
pub fn skinned() -> Feed {
    Feed {
        stride: skin_streams::OUT_STRIDE,
        element: Box::new(|s| stream(s).map(skin_streams::element)),
    }
}

fn attribute(sem: &Semantic) -> Option<MeshVertexAttributeId> {
    Some(match stream(sem)? {
        Stream::Position => Mesh::ATTRIBUTE_POSITION.id,
        Stream::Normal => Mesh::ATTRIBUTE_NORMAL.id,
        Stream::Tangent => ATTRIBUTE_UNITY_TANGENT.id,
        Stream::Color => Mesh::ATTRIBUTE_COLOR.id,
        Stream::Uv(0) => Mesh::ATTRIBUTE_UV_0.id,
        Stream::Uv(1) => Mesh::ATTRIBUTE_UV_1.id,
        Stream::Uv(2) => ATTRIBUTE_UV_2.id,
        Stream::Uv(_) => ATTRIBUTE_UV_3.id,
    })
}

/// Where each input of `vs` sits in a vertex buffer of `layout`; streams the mesh lacks are
/// left to the pipeline's constants. Err: a stream is stored in a form the stage cannot read.
pub fn feed(vs: &Stage, layout: &MeshVertexBufferLayoutRef) -> Result<Feed, String> {
    let ids = layout.0.attribute_ids();
    let buffer = layout.0.layout();
    let mut found = Vec::new();
    for sem in &vs.semantics {
        let at = attribute(sem).and_then(|id| ids.iter().position(|a| *a == id));
        let Some(a) = at.and_then(|i| buffer.attributes.get(i)) else {
            continue;
        };
        use wgpu::VertexFormat::{Float32, Float32x2, Float32x3, Float32x4, Snorm16x4};
        if !matches!(a.format, Float32 | Float32x2 | Float32x3 | Float32x4 | Snorm16x4) {
            return Err(format!("{}{} is stored as {:?}", sem.name, sem.index, a.format));
        }
        found.push((sem.register, a.offset, a.format));
    }
    Ok(Feed {
        stride: buffer.array_stride,
        element: Box::new(move |s| found.iter().find(|f| f.0 == s.register).map(|f| (f.1, f.2))),
    })
}
