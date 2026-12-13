//! A skinned submesh as the skinning pre-pass reads and writes it: the bind pose with joints
//! and weights, and the finished vertex a translated stage reads, whose position, normal and
//! tangent the pre-pass rewrites each frame. Bevy-free: shader-oracle's `xlate-skin` packs with
//! this file. docs/client/MATERIALS-XLATE.md § Skinned.

use super::super::Channels;
use super::super::streams::Stream;
use rsf_shader_xlate::gpu::wgpu::VertexFormat;
use std::ops::Range;

/// Bytes per bind-pose vertex: `BindVertex` of `xlate_skin.wgsl`.
pub const BIND_STRIDE: usize = 80;
/// Floats per finished vertex: `STRIDE` of `xlate_skin.wgsl`.
const OUT_FLOATS: usize = 22;
pub const OUT_STRIDE: u64 = 4 * OUT_FLOATS as u64;
/// Unity's tangent for a mesh without one (`rsf_shader_xlate::gpu::mesh`), w included.
const NO_TANGENT: [f32; 4] = [1.0, 0.0, 0.0, 1.0];

pub struct SkinStreams {
    pub vertices: u32,
    /// Bevy space, tangent w with Unity's sign.
    pub bind: Vec<u8>,
    /// The finished buffer's first contents: the bind pose, and the streams skinning leaves.
    pub rest: Vec<u8>,
}

/// Where a stream sits in a finished vertex. Every stream is there: one the mesh lacks holds
/// what Unity feeds for it.
pub fn element(s: Stream) -> (u64, VertexFormat) {
    match s {
        Stream::Position => (0, VertexFormat::Float32x3),
        Stream::Normal => (12, VertexFormat::Float32x3),
        Stream::Tangent => (24, VertexFormat::Float32x4),
        Stream::Uv(i) => (40 + 8 * u64::from(i.min(3)), VertexFormat::Float32x2),
        Stream::Color => (72, VertexFormat::Float32x4),
    }
}

fn floats(out: &mut Vec<u8>, v: &[f32]) {
    out.extend(v.iter().flat_map(|x| x.to_le_bytes()));
}

/// The vertices of `range` (a submesh's, `Channels::submesh`). None: no joints or no normals.
pub fn pack(ch: &Channels, range: Range<usize>) -> Option<SkinStreams> {
    let (joints, weights) = ch.joints.as_ref()?;
    let normals = ch.normals.as_ref()?;
    let n = range.len();
    let mut bind = Vec::with_capacity(n * BIND_STRIDE);
    let mut rest = Vec::with_capacity(n * OUT_FLOATS * 4);
    for i in range {
        let [px, py, pz] = ch.positions[i];
        let [nx, ny, nz] = normals[i];
        // `Channels` negates w for Bevy; the stages want Unity's.
        let [tx, ty, tz, tw] = ch.tangents.as_ref().map_or(NO_TANGENT, |t| [t[i][0], t[i][1], t[i][2], -t[i][3]]);
        floats(&mut bind, &[px, py, pz, 1.0, nx, ny, nz, 0.0, tx, ty, tz, tw]);
        bind.extend(joints[i].iter().flat_map(|j| u32::from(*j).to_le_bytes()));
        floats(&mut bind, &weights[i]);
        floats(&mut rest, &[px, py, pz, nx, ny, nz, tx, ty, tz, tw]);
        let uv = |set: &Option<Vec<[f32; 2]>>| set.as_ref().map_or([0.0; 2], |u| u[i]);
        for set in [&ch.uv0, &ch.uv1, &ch.uv23[0], &ch.uv23[1]] {
            floats(&mut rest, &uv(set));
        }
        floats(&mut rest, &ch.colors.as_ref().map_or([1.0; 4], |c| c[i]));
    }
    Some(SkinStreams {
        vertices: n as u32,
        bind,
        rest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channels() -> Channels {
        Channels {
            positions: vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]],
            normals: Some(vec![[0.0, 1.0, 0.0]; 2]),
            tangents: Some(vec![[1.0, 0.0, 0.0, -1.0]; 2]),
            uv0: Some(vec![[0.25, 0.5]; 2]),
            uv1: None,
            uv23: [None, None],
            colors: None,
            joints: Some((vec![[3, 7, 0, 0]; 2], vec![[0.5, 0.5, 0.0, 0.0]; 2])),
        }
    }

    fn float_at(bytes: &[u8], at: usize) -> f32 {
        f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
    }

    #[test]
    fn layouts_match_the_shader_s() {
        let s = pack(&channels(), 1..2).unwrap_or_else(|| unreachable!());
        assert_eq!((s.vertices, s.bind.len(), s.rest.len()), (1, BIND_STRIDE, OUT_STRIDE as usize));
        assert_eq!(float_at(&s.bind, 0), 4.0);
        // Unity's tangent sign, in both buffers.
        assert_eq!((float_at(&s.bind, 44), float_at(&s.rest, 36)), (1.0, 1.0));
        assert_eq!(u32::from_le_bytes([s.bind[52], s.bind[53], s.bind[54], s.bind[55]]), 7);
        let (uv0, _) = element(Stream::Uv(0));
        let (color, _) = element(Stream::Color);
        assert_eq!(float_at(&s.rest, uv0 as usize + 4), 0.5);
        assert_eq!(float_at(&s.rest, color as usize), 1.0);
        assert_eq!(color + 16, OUT_STRIDE);
    }

    #[test]
    fn unskinned_meshes_have_no_streams() {
        let mut ch = channels();
        ch.joints = None;
        assert!(pack(&ch, 0..2).is_none());
    }
}
