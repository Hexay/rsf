//! rsf-game's side of a pose, built with rsf-game's own sources: the mesh streams as its loader
//! converts them (`mesh::channels`), the transform as `convert` mirrors it, Bevy's camera
//! matrices, the constants `mat_xlate::globals` derives from them, and `mat_xlate::streams`'
//! vertex feed and winding, and for skinned draws `mat_xlate::skin`'s streams and pre-pass.
//! Only the interleaving of a static mesh's vertex buffer is the oracle's.

#[allow(dead_code)]
#[path = "../../../../crates/rsf-game/src/mesh/channels.rs"]
mod channels;
#[allow(dead_code)]
#[path = "../../../../crates/rsf-game/src/mat_xlate/globals.rs"]
mod globals;
#[path = "../../../../crates/rsf-game/src/mat_xlate/streams.rs"]
mod streams;
#[allow(dead_code)]
#[path = "../../../../crates/rsf-game/src/mat_xlate/forward.rs"]
mod forward;
#[path = "../../../../crates/rsf-game/src/mat_xlate/skin"]
pub mod skin {
    pub mod gpu;
    pub mod streams;
}

use super::pose::Pose;
use crate::assets::Res;
use crate::convert;
use crate::material::surface::Cull;
use crate::ours::gpu::Gpu;
use bevy::math::{Mat4, Vec4, proj};
use channels::Channels;
use globals::{DrawConstants, Frame, ViewConstants};
use rsf_assets::typed;
use rsf_shader_xlate::interface::Semantic;
use std::ops::Range;
use streams::Stream;
use wgpu::VertexFormat;

/// Whether rsf-game has a value for the global `name` (else a translated pass reads zero).
pub fn feeds(name: &str) -> bool {
    globals::fed(name)
}

/// Whether rsf-game feeds the unfed global `name` as zero on purpose (`forward::STAND_INS`).
pub fn stand_in(name: &str) -> bool {
    forward::STAND_INS.contains(&name)
}

pub struct GameDraw {
    pub vertices: Vec<u8>,
    pub stride: u64,
    layout: Vec<(Stream, u64, VertexFormat)>,
    pub indices: Vec<u32>,
    pub winding: (Option<wgpu::Face>, wgpu::FrontFace),
    view: ViewConstants,
    draw: DrawConstants,
}

/// One stream of a submesh's vertex range, as the bytes of each vertex.
type Packed = (Stream, VertexFormat, Vec<Vec<u8>>);

fn push<T: bytemuck::Pod>(streams: &mut Vec<Packed>, s: Stream, f: VertexFormat, v: Option<&[T]>, range: &Range<usize>) {
    if let Some(v) = v {
        streams.push((s, f, v[range.clone()].iter().map(|x| bytemuck::bytes_of(x).to_vec()).collect()));
    }
}

impl GameDraw {
    pub fn new(mesh: &typed::Mesh<'_>, bytes: &[u8], submesh: usize, pose: &Pose, cull: Cull, size: (u32, u32)) -> Res<Self> {
        let ch = Channels::read(mesh, bytes, false)?;
        // rsf-game computes smooth normals for such a mesh, which only Bevy's mesh can do.
        let normals = ch.normals.as_deref().ok_or("mesh has no normals")?;
        let sub = mesh.submeshes.get(submesh).ok_or("no such submesh")?;
        let (range, indices) = ch.submesh(mesh, sub).ok_or("submesh is not a triangle list")?;
        let mut streams = Vec::new();
        use VertexFormat::{Float32x2, Float32x3, Float32x4, Snorm16x4};
        // The streams `mat_xlate::vertex::attribute` picks, in the formats `mesh::submesh` stores.
        push(&mut streams, Stream::Position, Float32x3, Some(&ch.positions[..]), &range);
        push(&mut streams, Stream::Normal, Float32x3, Some(normals), &range);
        push(&mut streams, Stream::Tangent, Snorm16x4, ch.unity_tangents().as_deref(), &range);
        push(&mut streams, Stream::Uv(0), Float32x2, ch.uv0.as_deref(), &range);
        push(&mut streams, Stream::Uv(1), Float32x2, ch.uv1.as_deref(), &range);
        push(&mut streams, Stream::Uv(2), Float32x2, ch.uv23[0].as_deref(), &range);
        push(&mut streams, Stream::Uv(3), Float32x2, ch.uv23[1].as_deref(), &range);
        push(&mut streams, Stream::Color, Float32x4, ch.colors.as_deref(), &range);
        let mut layout = Vec::new();
        let mut stride = 0;
        for (s, f, _) in &streams {
            layout.push((*s, stride, *f));
            stride += f.size();
        }
        let mut vertices = Vec::with_capacity(range.len() * stride as usize);
        for i in 0..range.len() {
            for (_, _, values) in &streams {
                vertices.extend(&values[i]);
            }
        }
        let world = convert::transform(pose.position.to_array(), pose.rotation.to_array(), pose.scale.to_array()).to_matrix();
        Ok(Self::placed((vertices, stride, layout), indices, world, pose, cull, size))
    }

    /// A SkinnedMeshRenderer's submesh under `joints` (`mat_xlate::skin`): finished by the
    /// pre-pass on `g`, drawn with an identity object matrix.
    pub fn skinned(g: &Gpu, (mesh, bytes, submesh): (&typed::Mesh<'_>, &[u8], usize), joints: &[[f32; 16]], pose: &Pose, cull: Cull, size: (u32, u32)) -> Res<Self> {
        let ch = Channels::read(mesh, bytes, true)?;
        let sub = mesh.submeshes.get(submesh).ok_or("no such submesh")?;
        let (range, indices) = ch.submesh(mesh, sub).ok_or("submesh is not a triangle list")?;
        let packed = skin::streams::pack(&ch, range).ok_or("mesh has no joints or no normals")?;
        let vertices = super::skin::game_vertices(g, &packed, joints)?;
        let all = [Stream::Position, Stream::Normal, Stream::Tangent, Stream::Uv(0), Stream::Uv(1), Stream::Uv(2), Stream::Uv(3), Stream::Color];
        let layout = all.map(|s| (s, skin::streams::element(s).0, skin::streams::element(s).1)).to_vec();
        Ok(Self::placed((vertices, skin::streams::OUT_STRIDE, layout), indices, Mat4::IDENTITY, pose, cull, size))
    }

    fn placed((vertices, stride, layout): (Vec<u8>, u64, Vec<(Stream, u64, VertexFormat)>), indices: Vec<u32>, world: Mat4, pose: &Pose, cull: Cull, size: (u32, u32)) -> Self {
        let world_from_view = convert::transform(pose.camera.0.to_array(), pose.camera.1.to_array(), [1.0; 3]).to_matrix();
        // Bevy's `PerspectiveProjection::get_clip_from_view`.
        let clip_from_view = proj::perspective_infinite_reverse(pose.fov_v.to_radians(), size.0 as f32 / size.1 as f32, pose.near);
        let frame = Frame {
            seconds: pose.seconds,
            sh: pose.sh.map(Vec4::from_array),
            light_dir: pose.light_dir.into(),
        };
        Self {
            vertices,
            stride,
            layout,
            indices,
            winding: streams::winding(cull, globals::flipped(world)),
            view: ViewConstants::new(clip_from_view * world_from_view.inverse(), world_from_view, clip_from_view, size, pose.far, frame),
            draw: DrawConstants::new(world),
        }
    }

    pub fn element(&self, sem: &Semantic) -> Option<(u64, VertexFormat)> {
        let s = streams::stream(sem)?;
        self.layout.iter().find(|l| l.0 == s).map(|l| (l.1, l.2))
    }

    pub fn value(&self, name: &str) -> Option<Vec<[f32; 4]>> {
        globals::value(name, &self.view, &self.draw)
    }
}
