//! The client's terrain normal texture (`TerrainHeightMap.NormalTexture`, the shaders'
//! `Terrain_Normal`): half the height map's resolution, normals past 50 degrees of slope bent
//! toward up by 70 degrees, packed as `BitUtility.EncodeNormal` (G = z, A = x). The client then
//! BC3-compresses it (`Texture2D.Compress`); this is the texture before compression.

use super::Terrain;
use crate::math::slerp::slerp;
use crate::math::{Vec3, v3};

/// `(side, texels)` row-major, rows south to north, linear RGBA8.
///
/// port: TerrainHeightMap.GenerateTextures (the normal-texture half)
pub fn normal_texture(t: &Terrain) -> (usize, Vec<[u8; 4]>) {
    let side = ((t.res() - 1) / 2).max(1) as usize;
    let mut out = vec![[0u8; 4]; side * side];
    for (z, row) in out.chunks_mut(side).enumerate() {
        let nz = (z as f32 + 0.5) / side as f32;
        for (x, texel) in row.iter_mut().enumerate() {
            let nx = (x as f32 + 0.5) / side as f32;
            let n = t.normal01(nx, nz);
            let bend = inverse_lerp(50.0, 70.0, angle_from_up(n));
            *texel = encode_normal(slerp(n, Vec3::UP, bend));
        }
    }
    (side, out)
}

/// `Vector3.Angle(Vector3.up, n)` in degrees.
fn angle_from_up(n: Vec3) -> f32 {
    let len = n.length();
    if len < 1e-15 {
        return 0.0;
    }
    (n.y / len).clamp(-1.0, 1.0).acos().to_degrees()
}

/// `Mathf.InverseLerp`, clamped.
fn inverse_lerp(a: f32, b: f32, v: f32) -> f32 {
    ((v - a) / (b - a)).clamp(0.0, 1.0)
}

/// `BitUtility.EncodeNormal` then Unity's Color -> Color32 rounding.
fn encode_normal(n: Vec3) -> [u8; 4] {
    // Mathf.Round is Math.Round: halves go to even.
    let b = |c: f32| (((c + 1.0) * 0.5).clamp(0.0, 1.0) * 255.0).round_ties_even() as u8; // as-ok: clamped
    let (x, z) = (b(n.x), b(n.z));
    [z, z, z, x]
}

/// Inverse of [`encode_normal`] as the terrain shader reads it (x from A, z from G).
pub fn decode_normal(t: [u8; 4]) -> Vec3 {
    let x = t[3] as f32 / 255.0 * 2.0 - 1.0;
    let z = t[1] as f32 / 255.0 * 2.0 - 1.0;
    v3(x, (1.0 - (x * x + z * z).min(1.0)).sqrt(), z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_is_up_and_steep_slopes_bend_up() {
        let res = 65usize;
        let flat = vec![16000i16; res * res];
        let t = Terrain::new(1000, flat.clone(), &flat).unwrap_or_else(|| panic!("terrain"));
        let (side, px) = normal_texture(&t);
        assert_eq!(side, 32);
        assert_eq!(px[0], [128, 128, 128, 128]);
        // 80 degrees of slope sits past 70: fully bent to up.
        let steep = v3(80f32.to_radians().sin(), 80f32.to_radians().cos(), 0.0);
        let bent = slerp(steep, Vec3::UP, inverse_lerp(50.0, 70.0, angle_from_up(steep)));
        assert!(decode_normal(encode_normal(bent)).y > 0.99);
        assert!((angle_from_up(v3(0.0, 1.0, 1.0)) - 45.0).abs() < 1e-4);
    }
}
