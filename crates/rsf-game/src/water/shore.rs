//! The shore vector map vanilla's TerrainTexturing builds at load: on a grid of
//! `closest_pow2(heightmap res) / 2` texels covering the terrain, the signed distance to the
//! waterline (land negative) and the unit direction towards it, from a nearest-seed distance
//! transform of the land mask (seeds: land texels touching water), one pass of a 7-tap blur
//! (taps every 2 texels) and Sobel gradients. Distances here are metres (vanilla stores texels
//! and scales in the shader). Only the ocean counts as water: land = terrain at or above
//! `level` (lakes and rivers are not in the mask).

use crate::terrain::heights::Heights;

/// With no land at all every texel is this far out (vanilla's default).
const FAR: f32 = 10000.0;
const BLUR_OFFSETS: [isize; 7] = [-6, -4, -2, 0, 2, 4, 6];
const BLUR_WEIGHTS: [f32; 7] = [
    1.0 / 32.0,
    7.0 / 64.0,
    7.0 / 32.0,
    9.0 / 32.0,
    7.0 / 32.0,
    7.0 / 64.0,
    1.0 / 32.0,
];

pub struct ShoreMap {
    pub size: usize,
    /// Per texel (row z, column x): direction to shore (Unity x, z), signed distance (m),
    /// terrain height (Unity y).
    pub texels: Vec<[f32; 4]>,
}

/// Unity's `Mathf.ClosestPowerOfTwo`.
pub fn closest_pow2(v: usize) -> usize {
    let up = v.next_power_of_two();
    if up - v <= v - up / 2 { up } else { up / 2 }
}

impl ShoreMap {
    pub fn build(h: &Heights, level: f32) -> Self {
        let size = (closest_pow2(h.res) >> 1).max(4);
        let scale = h.size / size as f32;
        let half = h.size * 0.5;
        let heights: Vec<f32> = (0..size * size)
            .map(|i| {
                let (x, z) = ((i % size) as f32 + 0.5, (i / size) as f32 + 0.5);
                h.bilinear(x * scale - half, z * scale - half)
            })
            .collect();
        let land: Vec<bool> = heights.iter().map(|&y| y >= level).collect();
        let mut dist = if land.iter().any(|&l| l) {
            let mut d = signed_distance(&land, size);
            blur(&mut d, size);
            d
        } else {
            vec![FAR / scale; size * size]
        };
        dist.iter_mut().for_each(|d| *d *= scale);
        let texels = (0..size * size)
            .map(|i| {
                let [dx, dz] = sobel_dir(&dist, size, i % size, i / size);
                [dx, dz, dist[i], heights[i]]
            })
            .collect();
        Self { size, texels }
    }
}

/// Distance in texels to the nearest seed, negative on land; seeds sit on land.
fn signed_distance(land: &[bool], n: usize) -> Vec<f32> {
    let w = n + 2;
    let mut near = vec![(0i32, 0i32); w * w];
    let mut d = vec![f32::INFINITY; w * w];
    let is = |x: usize, z: usize| land[z * n + x];
    for z in 1..n - 1 {
        for x in 1..n - 1 {
            if is(x, z) && [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)].iter().any(|&(a, b)| !is(a, b)) {
                let p = (z + 1) * w + x + 1;
                near[p] = (x as i32 + 1, z as i32 + 1);
                d[p] = 0.0;
            }
        }
    }
    let mut relax = |x: usize, z: usize, nbs: [(isize, isize); 4]| {
        let p = z * w + x;
        for (ox, oz) in nbs {
            let q = (z as isize + oz) as usize * w + (x as isize + ox) as usize;
            if d[q].is_finite() {
                let (sx, sz) = near[q];
                let c = (((x as i32 - sx).pow(2) + (z as i32 - sz).pow(2)) as f32).sqrt();
                if c < d[p] {
                    d[p] = c;
                    near[p] = near[q];
                }
            }
        }
    };
    for z in 1..w - 1 {
        for x in 1..w - 1 {
            relax(x, z, [(-1, -1), (0, -1), (1, -1), (-1, 0)]);
        }
    }
    for z in (1..w - 1).rev() {
        for x in (1..w - 1).rev() {
            relax(x, z, [(1, 0), (-1, 1), (0, 1), (1, 1)]);
        }
    }
    (0..n * n)
        .map(|i| {
            let v = d[(i / n + 1) * w + i % n + 1];
            if land[i] { -v } else { v }
        })
        .collect()
}

fn blur(d: &mut [f32], n: usize) {
    let tap = |src: &[f32], i: usize, along_x: bool| {
        let (x, z) = ((i % n) as isize, (i / n) as isize);
        BLUR_OFFSETS.iter().zip(BLUR_WEIGHTS).map(|(&o, w)| {
            let (sx, sz) = if along_x { ((x + o).clamp(0, n as isize - 1), z) } else { (x, (z + o).clamp(0, n as isize - 1)) };
            src[sz as usize * n + sx as usize] * w
        }).sum::<f32>()
    };
    let tmp: Vec<f32> = (0..n * n).map(|i| tap(d, i, true)).collect();
    for (i, v) in d.iter_mut().enumerate() {
        *v = tap(&tmp, i, false);
    }
}

/// Unit vector down the distance gradient (towards the waterline from either side), edge texels
/// copied from their inner neighbour as vanilla does.
fn sobel_dir(d: &[f32], n: usize, x: usize, z: usize) -> [f32; 2] {
    let (x, z) = (x.clamp(1, n - 2) as isize, z.clamp(1, n - 2) as isize);
    let at = |dx: isize, dz: isize| d[((z + dz).clamp(0, n as isize - 1) * n as isize + (x + dx).clamp(0, n as isize - 1)) as usize];
    let gx = at(1, -1) + 2.0 * at(1, 0) + at(1, 1) - (at(-1, -1) + 2.0 * at(-1, 0) + at(-1, 1));
    let gz = at(-1, 1) + 2.0 * at(0, 1) + at(1, 1) - (at(-1, -1) + 2.0 * at(0, -1) + at(1, -1));
    let len = gx.hypot(gz);
    if len > 1e-6 { [-gx / len, -gz / len] } else { [0.0, 0.0] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_pow2_matches_unity() {
        assert_eq!(closest_pow2(1025), 1024);
        assert_eq!(closest_pow2(2049), 2048);
        assert_eq!(closest_pow2(3000), 2048);
        assert_eq!(closest_pow2(3100), 4096);
    }

    #[test]
    fn a_half_plane_coast_gives_signed_distance_and_points_to_shore() {
        let n = 64;
        // Land where x >= 32.
        let land: Vec<bool> = (0..n * n).map(|i| i % n >= 32).collect();
        let mut d = signed_distance(&land, n);
        assert_eq!(d[10 * n + 32], 0.0);
        assert!((d[10 * n + 22] - 10.0).abs() < 1e-4, "sea side positive");
        assert!((d[10 * n + 40] + 8.0).abs() < 1e-4, "land side negative");
        blur(&mut d, n);
        let dir = sobel_dir(&d, n, 20, 30);
        assert!(dir[0] > 0.99, "at sea the shore is towards +x: {dir:?}");
    }
}
