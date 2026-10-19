//! The sky as float cubemap texels, evaluated with the CPU scattering the way TOD's reflection
//! probe sees it (the `Time of Day/Skybox` material: no Mie lobe, no halo).

use super::scatter;
use super::state::SkyFrame;

pub const FACE: u32 = 64;

/// World direction of a cube texel; `u`, `v` in -1..1 (right, down), wgpu face order.
fn direction(face: u32, u: f32, v: f32) -> [f32; 3] {
    match face {
        0 => [1.0, -v, -u],
        1 => [-1.0, -v, u],
        2 => [u, 1.0, v],
        3 => [u, -1.0, -v],
        4 => [u, -v, 1.0],
        _ => [-u, -v, -1.0],
    }
}

/// Linear RGBA f32 texels for all six faces (Bevy world axes; the scattering runs in Unity's).
pub fn texels(frame: &SkyFrame) -> Vec<f32> {
    let mut out = Vec::with_capacity((FACE * FACE * 4 * 6) as usize);
    for face in 0..6 {
        for y in 0..FACE {
            for x in 0..FACE {
                let u = (x as f32 + 0.5) / FACE as f32 * 2.0 - 1.0;
                let v = (y as f32 + 0.5) / FACE as f32 * 2.0 - 1.0;
                let d = direction(face, u, v);
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                let unity = [d[0] / len, d[1] / len, -d[2] / len];
                out.extend(scatter::color(&frame.scatter, unity, false));
                out.push(1.0);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_point_where_wgpu_expects() {
        assert_eq!(direction(2, 0.0, 0.0), [0.0, 1.0, 0.0]);
        assert_eq!(direction(3, 0.0, 0.0), [0.0, -1.0, 0.0]);
        assert!(direction(0, 0.0, -1.0)[1] > 0.0);
    }
}
