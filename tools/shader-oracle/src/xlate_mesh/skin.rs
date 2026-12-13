//! `xlate-mesh --skinned`: a SkinnedMeshRenderer's submesh under a posed rig, both ways. The
//! reference skins the Unity-space mesh on the CPU with Unity's own matrices (bone world x bind
//! pose) and draws it with an identity object matrix; ours packs the game's streams, runs the
//! game's skinning pre-pass on the device with the game's joint matrices and reads the finished
//! vertices back for the translated draw. docs/client/MATERIALS-XLATE.md § Skinned.

use super::game::skin::gpu::{Skinner, bind_buffer};
use super::game::skin::streams::SkinStreams;
use super::rig::Posed;
use crate::assets::Res;
use crate::convert;
use crate::ours::gpu::Gpu;
use crate::scene::Vertex;
use bevy::math::{Mat4, Vec3, Vec4};
use rsf_assets::typed::{self, Attribute};

const MIRROR: Mat4 = Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::NEG_Z, Vec4::W);

/// Unity's skinning matrix per bone, and the same as rsf-game's joints hold it (Bevy space:
/// joint transform x `convert::matrix` of the bind pose).
pub fn matrices(mesh: &typed::Mesh<'_>, posed: &Posed) -> Res<(Vec<Mat4>, Vec<[f32; 16]>)> {
    if mesh.bind_poses.len() != posed.worlds.len() {
        return Err(format!("{} bind poses, {} bones", mesh.bind_poses.len(), posed.worlds.len()).into());
    }
    let pairs = posed.worlds.iter().zip(&mesh.bind_poses);
    let unity = pairs.clone().map(|(w, b)| *w * Mat4::from_cols_array(b).transpose()).collect();
    let game = pairs.map(|(w, b)| (MIRROR * *w * MIRROR * convert::matrix(*b)).to_cols_array()).collect();
    Ok((unity, game))
}

/// `rest` skinned by `palette`: position, normal and tangent through the blended matrix, as
/// stored weights give it. Also the result's bounds as (centre, extent).
pub fn reference(mesh: &typed::Mesh<'_>, bytes: &[u8], rest: &[Vertex], palette: &[Mat4]) -> Res<(Vec<Vertex>, [[f32; 3]; 2])> {
    let layout = mesh.layout()?;
    let v = layout.bind(bytes)?;
    let indices = v.attribute(Attribute::BlendIndices).ok_or("no blend indices")?;
    let weights = v.attribute(Attribute::BlendWeight);
    let bones = indices.to_u32::<4>();
    let used = indices.components();
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    let mut out = Vec::with_capacity(rest.len());
    for (i, vertex) in rest.iter().enumerate() {
        let w = weights.map_or([1.0, 0.0, 0.0, 0.0], |a| a.f32::<4>(i));
        let mut m = Mat4::ZERO;
        for k in 0..used.min(4) {
            m += *palette.get(bones[i][k] as usize).ok_or("a blend index names no bone")? * w[k];
        }
        let p = m.transform_point3(vertex.pos.into());
        let [tx, ty, tz, tw] = vertex.tangent;
        let t = m.transform_vector3(Vec3::new(tx, ty, tz));
        (lo, hi) = (lo.min(p), hi.max(p));
        out.push(Vertex {
            pos: p.into(),
            normal: m.transform_vector3(vertex.normal.into()).into(),
            tangent: [t.x, t.y, t.z, tw],
            ..*vertex
        });
    }
    Ok((out, [((lo + hi) * 0.5).into(), ((hi - lo) * 0.5).into()]))
}

/// The finished vertices of `streams` under `joints`, read back from the device.
pub fn game_vertices(g: &Gpu, streams: &SkinStreams, joints: &[[f32; 16]]) -> Res<Vec<u8>> {
    let skinner = Skinner::new(&g.device);
    let bind = bind_buffer(&g.device, streams);
    let target = skinner.target(&g.device, streams, &bind, joints.len());
    let size = streams.rest.len() as u64;
    let read = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = g.device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        skinner.skin(&g.queue, &mut pass, &target, joints);
    }
    enc.copy_buffer_to_buffer(&target.vertices, 0, &read, 0, size);
    g.queue.submit([enc.finish()]);
    let slice = read.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    g.device.poll(wgpu::PollType::wait_indefinitely())?;
    let data = slice.get_mapped_range().map_err(|e| format!("map skinned vertices: {e:?}"))?;
    Ok(data.to_vec())
}
