//! CPU decode of the packed G-buffer (`assets/shaders/rrp_gbuffer.wesl`) into vanilla's four
//! targets as a D3D readback of their formats yields them (shader-oracle `d3d/readback.rs`):
//! RT0/RT1 sRGB-decoded, RT2 raw UNORM (w = tag / 3), RT3 float. For `--dump-passes`.

fn srgb_decode(byte: u32) -> f32 {
    let c = byte as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn rgba8_srgb(w: u32) -> [f32; 4] {
    let b = |i: u32| (w >> (8 * i)) & 255;
    [
        srgb_decode(b(0)),
        srgb_decode(b(1)),
        srgb_decode(b(2)),
        b(3) as f32 / 255.0,
    ]
}

fn rgb9e5(v: u32) -> [f32; 3] {
    let scale = 2f32.powi(((v >> 27) & 31) as i32 - 15 - 9);
    [0, 9, 18].map(|at| ((v >> at) & 511) as f32 * scale)
}

/// Vanilla's foliage G-buffer pass sets RT3.a = (256 + low byte) / 65535; the low byte (shadow
/// intensity, decal mask) has no equivalent here.
const FOLIAGE_RT3_ALPHA: f32 = 256.0 / 65535.0;

/// `[rt0, rt1, rt2, rt3]` of one texel; an unwritten texel is all zeros, as a cleared target.
pub fn decode(w: [u32; 4]) -> [[f32; 4]; 4] {
    if w[2] == 0 {
        return [[0.0; 4]; 4];
    }
    let c = |at: u32| ((w[2] >> at) & 1023) as f32 / 1023.0;
    let tag = w[2] >> 30;
    let zbits = (w[2] >> 20) & 1023;
    let foliage = (tag | ((zbits >> 6) & 12)) == 9;
    let [r, g, b] = rgb9e5(w[3]);
    [
        rgba8_srgb(w[0]),
        rgba8_srgb(w[1]),
        [c(0), c(10), c(20), tag as f32 / 3.0],
        [r, g, b, if foliage { FOLIAGE_RT3_ALPHA } else { 0.0 }],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_each_target() {
        // RT0 = sRGB (255, 0, 188) occlusion 51; RT2 = foliage (x 1023, y 511, z 512 + 4, tag 1).
        let rt2 = 1023 | (511 << 10) | (516 << 20) | (1 << 30);
        // 1.0 in RGB9E5: mantissa 256 at exponent 16 (2^(16 - 24) * 256).
        let one = (16 << 27) | 256;
        let t = decode([255 | (188 << 16) | (51 << 24), 0, rt2, one]);
        assert!((t[0][0] - 1.0).abs() < 1e-6 && t[0][1] == 0.0 && (t[0][2] - 0.5029).abs() < 1e-3);
        assert!((t[0][3] - 0.2).abs() < 1e-6);
        assert!(t[2][0] == 1.0 && (t[2][1] - 511.0 / 1023.0).abs() < 1e-7);
        assert!((t[2][3] - 1.0 / 3.0).abs() < 1e-7);
        assert_eq!(t[3], [1.0, 0.0, 0.0, FOLIAGE_RT3_ALPHA]);
        assert_eq!(decode([7, 7, 0, 7]), [[0.0; 4]; 4]);
    }
}
