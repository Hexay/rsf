//! A translated vertex stage's inputs fed from a Bevy mesh's vertex buffer.

use crate::material::vertex::{ATTRIBUTE_UV_2, ATTRIBUTE_UV_3};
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

fn attribute(sem: &Semantic) -> Option<MeshVertexAttributeId> {
    Some(match (sem.name.to_ascii_uppercase().as_str(), sem.index) {
        ("POSITION", 0) => Mesh::ATTRIBUTE_POSITION.id,
        ("NORMAL", 0) => Mesh::ATTRIBUTE_NORMAL.id,
        ("TANGENT", 0) => Mesh::ATTRIBUTE_TANGENT.id,
        ("COLOR", 0) => Mesh::ATTRIBUTE_COLOR.id,
        ("TEXCOORD", 0) => Mesh::ATTRIBUTE_UV_0.id,
        ("TEXCOORD", 1) => Mesh::ATTRIBUTE_UV_1.id,
        ("TEXCOORD", 2) => ATTRIBUTE_UV_2.id,
        ("TEXCOORD", 3) => ATTRIBUTE_UV_3.id,
        _ => return None,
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
        use wgpu::VertexFormat::{Float32, Float32x2, Float32x3, Float32x4};
        if !matches!(a.format, Float32 | Float32x2 | Float32x3 | Float32x4) {
            return Err(format!("{}{} is stored as {:?}", sem.name, sem.index, a.format));
        }
        found.push((sem.register, a.offset, a.format));
    }
    Ok(Feed {
        stride: buffer.array_stride,
        element: Box::new(move |s| found.iter().find(|f| f.0 == s.register).map(|f| (f.1, f.2))),
    })
}
