//! SSIM on luma (Wang et al. 2004: 11-tap Gaussian, sigma 1.5, K1 0.01, K2 0.03) and a
//! three-scale variant (SSIM per dyadic scale, weighted 0.5/0.3/0.2 fine to coarse).

use crate::img::{Plane, half_mask};

const C1: f32 = 0.0001;
const C2: f32 = 0.0009;
const SCALE_WEIGHTS: [f64; 3] = [0.5, 0.3, 0.2];

fn kernel() -> [f32; 11] {
    let mut k = [0.0f32; 11];
    for (i, v) in k.iter_mut().enumerate() {
        let d = i as f32 - 5.0;
        *v = (-d * d / (2.0 * 1.5 * 1.5)).exp();
    }
    let sum: f32 = k.iter().sum();
    k.map(|v| v / sum)
}

/// Separable Gaussian blur, edges clamped.
fn blur(p: &Plane) -> Plane {
    let k = kernel();
    let (w, h) = (p.w, p.h);
    let mut tmp = Plane::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut s = 0.0;
            for (i, kv) in k.iter().enumerate() {
                let xx = (x as isize + i as isize - 5).clamp(0, w as isize - 1) as usize;
                s += kv * p.at(xx, y);
            }
            tmp.v[y * w + x] = s;
        }
    }
    let mut out = Plane::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut s = 0.0;
            for (i, kv) in k.iter().enumerate() {
                let yy = (y as isize + i as isize - 5).clamp(0, h as isize - 1) as usize;
                s += kv * tmp.at(x, yy);
            }
            out.v[y * w + x] = s;
        }
    }
    out
}

fn product(a: &Plane, b: &Plane) -> Plane {
    Plane {
        w: a.w,
        h: a.h,
        v: a.v.iter().zip(&b.v).map(|(x, y)| x * y).collect(),
    }
}

/// Per-pixel SSIM of two same-sized luma planes.
pub fn ssim_map(a: &Plane, b: &Plane) -> Plane {
    let (ma, mb) = (blur(a), blur(b));
    let (saa, sbb, sab) = (
        blur(&product(a, a)),
        blur(&product(b, b)),
        blur(&product(a, b)),
    );
    let v = (0..a.v.len())
        .map(|i| {
            let (mx, my) = (ma.v[i], mb.v[i]);
            let vx = (saa.v[i] - mx * mx).max(0.0);
            let vy = (sbb.v[i] - my * my).max(0.0);
            let cov = sab.v[i] - mx * my;
            ((2.0 * mx * my + C1) * (2.0 * cov + C2)) / ((mx * mx + my * my + C1) * (vx + vy + C2))
        })
        .collect();
    Plane { w: a.w, h: a.h, v }
}

/// Mean of `p` over the compared pixels.
pub fn masked_mean(p: &Plane, mask: &[bool]) -> f64 {
    let (sum, n) =
        p.v.iter()
            .zip(mask)
            .filter(|(_, m)| **m)
            .fold((0.0f64, 0usize), |(s, n), (v, _)| {
                (s + f64::from(*v), n + 1)
            });
    if n == 0 { 1.0 } else { sum / n as f64 }
}

/// (single-scale mean SSIM, three-scale SSIM, the full-resolution map).
pub fn ssim(a: &Plane, b: &Plane, mask: &[bool]) -> (f64, f64, Plane) {
    let map = ssim_map(a, b);
    let s0 = masked_mean(&map, mask);
    let (mut pa, mut pb, mut m) = (a.clone(), b.clone(), mask.to_vec());
    let mut ms = SCALE_WEIGHTS[0] * s0;
    for w in &SCALE_WEIGHTS[1..] {
        if pa.w < 22 || pa.h < 22 {
            ms += w * s0;
            continue;
        }
        m = half_mask(&m, pa.w, pa.h);
        pa = pa.half();
        pb = pb.half();
        ms += w * masked_mean(&ssim_map(&pa, &pb), &m);
    }
    (s0, ms, map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(w: usize, h: usize, seed: u32) -> Plane {
        let mut s = seed;
        let v = (0..w * h)
            .map(|_| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (s >> 8) as f32 / (1u32 << 24) as f32
            })
            .collect();
        Plane { w, h, v }
    }

    #[test]
    fn identical_is_one_and_noise_is_low() {
        let a = noise(48, 40, 1);
        let mask = vec![true; 48 * 40];
        let (s, ms, _) = ssim(&a, &a, &mask);
        assert!((s - 1.0).abs() < 1e-6 && (ms - 1.0).abs() < 1e-6);
        let (s, _, _) = ssim(&a, &noise(48, 40, 2), &mask);
        assert!(s < 0.2, "{s}");
        let brighter = Plane {
            v: a.v.iter().map(|v| v * 0.8 + 0.1).collect(),
            ..a.clone()
        };
        let (s, _, _) = ssim(&a, &brighter, &mask);
        assert!(s > 0.8 && s < 1.0, "{s}");
    }
}
