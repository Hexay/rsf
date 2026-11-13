//! `Mathf.PerlinNoise`, read from the Linux UnityPlayer.so (26139947: icall 0x7f8490, noise at
//! 0xc29250, table at 0x2d3cc0): Perlin's improved noise at z = 0 over |x|, |y|, then
//! `(n + 0.69) / 1.483` with no clamp. Same op order as the SSE code (no FMA).

const P: [u8; 256] = [
    151, 160, 137, 91, 90, 15, 131, 13, 201, 95, 96, 53, 194, 233, 7, 225, 140, 36, 103, 30, 69, 142, 8, 99, 37, 240, 21, 10, 23, 190, 6, 148,
    247, 120, 234, 75, 0, 26, 197, 62, 94, 252, 219, 203, 117, 35, 11, 32, 57, 177, 33, 88, 237, 149, 56, 87, 174, 20, 125, 136, 171, 168, 68, 175,
    74, 165, 71, 134, 139, 48, 27, 166, 77, 146, 158, 231, 83, 111, 229, 122, 60, 211, 133, 230, 220, 105, 92, 41, 55, 46, 245, 40, 244, 102, 143, 54,
    65, 25, 63, 161, 1, 216, 80, 73, 209, 76, 132, 187, 208, 89, 18, 169, 200, 196, 135, 130, 116, 188, 159, 86, 164, 100, 109, 198, 173, 186, 3, 64,
    52, 217, 226, 250, 124, 123, 5, 202, 38, 147, 118, 126, 255, 82, 85, 212, 207, 206, 59, 227, 47, 16, 58, 17, 182, 189, 28, 42, 223, 183, 170, 213,
    119, 248, 152, 2, 44, 154, 163, 70, 221, 153, 101, 155, 167, 43, 172, 9, 129, 22, 39, 253, 19, 98, 108, 110, 79, 113, 224, 232, 178, 185, 112, 104,
    218, 246, 97, 228, 251, 34, 242, 193, 238, 210, 144, 12, 191, 179, 162, 241, 81, 51, 145, 235, 249, 14, 239, 107, 49, 192, 214, 31, 181, 199, 106, 157,
    184, 84, 204, 176, 115, 121, 50, 45, 127, 4, 150, 254, 138, 236, 205, 93, 222, 114, 67, 29, 24, 72, 243, 141, 128, 195, 78, 66, 215, 61, 156, 180,
];

fn p(i: usize) -> usize {
    P[i & 255] as usize
}

fn fade(t: f32) -> f32 {
    let t = t.min(1.0);
    t * (t * t) * ((t * 6.0 + -15.0) * t + 10.0)
}

/// z = 0 gradient: `h & 15` picks ±x/±y (h 12 and 14: x, x).
fn grad(h: usize, x: f32, y: f32) -> f32 {
    let h = h & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h & 13 == 12 {
        x
    } else {
        0.0
    };
    (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
}

/// port: UnityEngine.Mathf.PerlinNoise
pub fn perlin_noise(x: f32, y: f32) -> f32 {
    let (ax, ay) = (x.abs(), y.abs());
    let (ix, iy) = (ax as i32, ay as i32);
    let (fx, fy) = (ax - ix as f32, ay - iy as f32);
    let (xi, yi) = ((ix & 255) as usize, (iy & 255) as usize);
    let (u, v) = (fade(fx), fade(fy));
    // 3D improved noise at z = 0: AA = p[A] + 0, so each corner hashes twice
    let a = p(xi) + yi;
    let b = p(xi + 1) + yi;
    let g00 = grad(p(p(a)), fx, fy);
    let g01 = grad(p(p(a + 1)), fx, fy + -1.0);
    let g10 = grad(p(p(b)), fx + -1.0, fy);
    let g11 = grad(p(p(b + 1)), fx + -1.0, fy + -1.0);
    let r0 = u * (g10 - g00) + g00;
    let r1 = u * (g11 - g01) + g01;
    let n = v * (r1 - r0) + r0;
    (n + 0.69) / 1.483
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lattice_points_are_the_offset() {
        assert_eq!(perlin_noise(0.0, 0.0), 0.69 / 1.483);
        assert_eq!(perlin_noise(3.0, -7.0), 0.69 / 1.483);
    }

    /// Values from the native icall (UnityPlayer.so's segments mapped and called directly).
    #[test]
    fn matches_unity_player() {
        let cases: [(u32, u32, u32); 8] = [
            (0x3f80_0000, 0x3fc0_0000, 0x3f22_4403),
            (0x3dcc_cccd, 0x3f19_999a, 0x3eaf_8755),
            (0xc2c8_0000, 0x4348_cccd, 0x3f1f_a1fe),
            (0x43a6_c000, 0xc120_0000, 0x3e03_318b),
            (0x4479_c000, 0x44fa_2000, 0x3eee_3846),
            (0xbf35_04f3, 0x3e4c_cccd, 0x3eae_3404),
            (0x42f6_e979, 0xc2a5_d70a, 0x3ec6_3af4),
            (0x3c23_d70a, 0x3d75_c28f, 0x3ef1_078b),
        ];
        for (x, y, want) in cases {
            assert_eq!(perlin_noise(f32::from_bits(x), f32::from_bits(y)).to_bits(), want, "{x:08x} {y:08x}");
        }
    }

    #[test]
    fn mirrored_in_both_axes() {
        assert_eq!(perlin_noise(1.37, 2.5).to_bits(), perlin_noise(-1.37, -2.5).to_bits());
    }
}
