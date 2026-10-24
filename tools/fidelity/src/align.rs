//! Geometric alignment of ours against the reference, on Sobel gradient magnitude (structure,
//! not brightness): a global similarity warp `ours(c + s·(p − c) + d) ≈ ref(p)` (c = centre) and
//! per-tile residual shifts. Scale ≠ 1 means a FOV mismatch, a uniform shift a view-angle
//! mismatch, tile shifts that disagree a camera-position mismatch (parallax).
//!
//! The warp is fitted on the tiles that agree with each other (`align_tiles::robust_fit`): when
//! some tiles move differently (parallax), only the largest agreeing group sets scale and shift,
//! and the others show up as parallax instead of bending the global fit.

use crate::align_tiles::{TILE_RADIUS, Tile, measure_tiles, robust_fit};
use crate::img::{Plane, half_mask};
use rayon::prelude::*;

/// Pixel region `[x0, y0, x1, y1)`.
pub(crate) type Region = [usize; 4];

#[derive(Debug, Clone, PartialEq)]
pub struct Alignment {
    /// Content offset of ours vs the reference, full-resolution pixels (+x right, +y down).
    pub shift: [f64; 2],
    /// < 1: ours shows more (wider FOV).
    pub scale: f64,
    /// Largest residual tile shift among textured tiles, full-resolution pixels.
    pub parallax_px: f64,
    /// Correlation at the solution (gradient NCC), for confidence.
    pub ncc: f64,
    /// Coarse-search peak NCC minus the mean over all searched shifts: near 0 when the frames
    /// share no structure (a flat correlation surface), whatever the peak's value.
    pub peak_margin: f64,
    /// `[x0, y0, x1, y1, dx, dy]` per tile (full-resolution px); NaN shift = untextured tile.
    pub tiles: Vec<[f64; 6]>,
}

pub(crate) struct Level {
    pub a: Plane,
    pub b: Plane,
    pub mask: Vec<bool>,
}

/// Gradient NCC of `a` against `b` warped by (scale, shift) about the centre, over `region`.
/// Gotcha: the row hoisting and the integer-shift path reproduce the per-pixel bilinear maths
/// bit for bit (`fidelity passes` reports must not move); keep them in step with `Plane::sample`.
pub(crate) fn ncc(l: &Level, s: f64, d: [f64; 2], r: Region) -> f64 {
    let (cx, cy) = (l.a.w as f64 / 2.0, l.a.h as f64 / 2.0);
    let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut n, mut candidates) = (0usize, 0usize);
    let (bw, bh) = ((l.b.w - 1) as f64, (l.b.h - 1) as f64);
    // s = 1 and a whole shift land on texel centres, where bilinear equals a plain read.
    let integral = s == 1.0 && d[0].fract() == 0.0 && d[1].fract() == 0.0;
    for y in r[1]..r[3] {
        let mask = &l.mask[y * l.a.w + r[0]..y * l.a.w + r[2]];
        let by = cy + s * (y as f64 - cy) + d[1];
        if by < 0.0 || by > bh {
            candidates += mask.iter().filter(|m| **m).count();
            continue;
        }
        let rows = l.b.rows_at(by as f32);
        for (x, _) in (r[0]..r[2]).zip(mask).filter(|(_, m)| **m) {
            candidates += 1;
            let bx = cx + s * (x as f64 - cx) + d[0];
            if bx < 0.0 || bx > bw {
                continue;
            }
            let vb = if integral {
                l.b.at(bx as usize, by as usize)
            } else {
                l.b.sample_rows(bx as f32, rows)
            };
            let (va, vb) = (f64::from(l.a.at(x, y)), f64::from(vb));
            sa += va;
            sb += vb;
            saa += va * va;
            sbb += vb * vb;
            sab += va * vb;
            n += 1;
        }
    }
    if n * 4 < candidates || n < 16 {
        return -1.0;
    }
    let nf = n as f64;
    let den = ((nf * saa - sa * sa) * (nf * sbb - sb * sb)).sqrt();
    if den <= 1e-12 {
        -1.0
    } else {
        (nf * sab - sa * sb) / den
    }
}

/// Best integer shift within `radius` of `around` (level pixels), its NCC, and the mean NCC over
/// the searched shifts (how much the peak stands out).
fn search_shift(
    l: &Level,
    s: f64,
    around: [f64; 2],
    radius: i32,
    r: Region,
) -> ([f64; 2], f64, f64) {
    let side = 2 * radius + 1;
    let shift_at = |i: i32| {
        let (dx, dy) = (i % side - radius, i / side - radius);
        [around[0] + f64::from(dx), around[1] + f64::from(dy)]
    };
    let vals: Vec<f64> = (0..side * side)
        .into_par_iter()
        .map(|i| ncc(l, s, shift_at(i), r))
        .collect();
    let mut best = (around, -2.0);
    let (mut sum, mut n) = (0.0, 0usize);
    for (i, &v) in (0..).zip(&vals) {
        if v > -1.0 {
            sum += v;
            n += 1;
        }
        if v > best.1 {
            best = (shift_at(i), v);
        }
    }
    (best.0, best.1, if n == 0 { best.1 } else { sum / n as f64 })
}

/// Vertex of the parabola through (-step, a), (0, b), (step, c).
fn parabola(a: f64, b: f64, c: f64, step: f64) -> f64 {
    let den = a - 2.0 * b + c;
    if den.abs() < 1e-12 {
        0.0
    } else {
        (0.5 * (a - c) / den * step).clamp(-step, step)
    }
}

fn full(l: &Level) -> Region {
    [0, 0, l.a.w, l.a.h]
}

/// `l`'s mask limited to the kept tiles (`tiles` are in pixels of a level `factor` times smaller).
fn keep_tiles(l: &Level, tiles: &[Tile], keep: &[bool], factor: usize) -> Level {
    let mut mask = vec![false; l.mask.len()];
    for (t, _) in tiles.iter().zip(keep).filter(|(_, k)| **k) {
        for y in t.r[1] * factor..(t.r[3] * factor).min(l.a.h) {
            for x in t.r[0] * factor..(t.r[2] * factor).min(l.a.w) {
                mask[y * l.a.w + x] = l.mask[y * l.a.w + x];
            }
        }
    }
    Level {
        a: l.a.clone(),
        b: l.b.clone(),
        mask,
    }
}

/// Aligns `ours` gradient magnitude to `reference`'s (same size; mask true = compared).
pub fn align(reference: &Plane, ours: &Plane, mask: &[bool]) -> Alignment {
    let l0 = Level {
        a: reference.clone(),
        b: ours.clone(),
        mask: mask.to_vec(),
    };
    let half = |l: &Level| Level {
        mask: half_mask(&l.mask, l.a.w, l.a.h),
        a: l.a.half(),
        b: l.b.half(),
    };
    let l1 = half(&l0);
    let l2 = half(&l1);
    let r2 = (l2.a.w / 16).max(4) as i32;
    let (d2, peak2, mean2) = search_shift(&l2, 1.0, [0.0, 0.0], r2, full(&l2));
    let wide = r2 + TILE_RADIUS;
    let c2 = [l2.a.w as f64 / 2.0, l2.a.h as f64 / 2.0];
    let pre = measure_tiles(&l2, 1.0, d2, wide);
    // The tile fit seeds the warp (the whole-frame coarse peak can sit on near content); only
    // tiles disagreeing with the majority narrow the pixels it is refined on.
    let (l1, l0, mut d1, mut s) = match robust_fit(&pre, c2) {
        Some(f) => {
            let outliers = f
                .inliers
                .iter()
                .zip(&pre)
                .any(|(i, t)| !i && t.shift.is_some());
            let seed = ([f.d[0] * 2.0, f.d[1] * 2.0], 1.0 + f.k);
            if outliers {
                let (k1, k0) = (
                    keep_tiles(&l1, &pre, &f.inliers, 2),
                    keep_tiles(&l0, &pre, &f.inliers, 4),
                );
                (k1, k0, seed.0, seed.1)
            } else {
                (l1, l0, seed.0, seed.1)
            }
        }
        None => (l1, l0, [d2[0] * 2.0, d2[1] * 2.0], 1.0),
    };
    for (lo, hi, step) in [(0.92, 1.08, 0.004), (-0.004, 0.004, 0.001)] {
        let (lo, hi) = if step < 0.002 {
            (s + lo, s + hi)
        } else {
            (lo, hi)
        };
        let mut scales = Vec::new();
        let mut v = lo;
        while v <= hi + 1e-9 {
            scales.push(v);
            v += step;
        }
        let vals: Vec<f64> = scales
            .par_iter()
            .map(|&v| ncc(&l1, v, d1, full(&l1)))
            .collect();
        let mut best = (s, -2.0);
        for (&v, &n) in scales.iter().zip(&vals) {
            if n > best.1 {
                best = (v, n);
            }
        }
        s = best.0;
        d1 = search_shift(&l1, s, d1, 2, full(&l1)).0;
    }
    let ds = 0.001;
    s += parabola(
        ncc(&l1, s - ds, d1, full(&l1)),
        ncc(&l1, s, d1, full(&l1)),
        ncc(&l1, s + ds, d1, full(&l1)),
        ds,
    );
    let (d0, best, _) = search_shift(&l0, s, [d1[0] * 2.0, d1[1] * 2.0], 1, full(&l0));
    let at = |dx: f64, dy: f64| ncc(&l0, s, [d0[0] + dx, d0[1] + dy], full(&l0));
    let shift = [
        d0[0] + parabola(at(-1.0, 0.0), best, at(1.0, 0.0), 1.0),
        d0[1] + parabola(at(0.0, -1.0), best, at(0.0, 1.0), 1.0),
    ];
    let (tiles, parallax_px) = tile_residuals(&l2, s, [shift[0] / 4.0, shift[1] / 4.0], wide);
    Alignment {
        shift,
        scale: s,
        parallax_px,
        ncc: best,
        peak_margin: peak2 - mean2,
        tiles,
    }
}

/// Every tile's residual shift against the final warp (searched at quarter resolution within
/// `wide` of it), as full-resolution `[x0, y0, x1, y1, dx, dy]`, and the largest.
fn tile_residuals(l: &Level, s: f64, d: [f64; 2], wide: i32) -> (Vec<[f64; 6]>, f64) {
    let mut worst: f64 = 0.0;
    let px = |v: usize| (v * 4) as f64;
    let tiles = measure_tiles(l, s, d, wide)
        .iter()
        .map(|t| {
            let (dx, dy) = t.shift.map_or((f64::NAN, f64::NAN), |td| {
                let res = [(td[0] - d[0]) * 4.0, (td[1] - d[1]) * 4.0];
                worst = worst.max(res[0].hypot(res[1]));
                (res[0], res[1])
            });
            [px(t.r[0]), px(t.r[1]), px(t.r[2]), px(t.r[3]), dx, dy]
        })
        .collect();
    (tiles, worst)
}

/// Equivalent view error of ours, degrees: (yaw, pitch); positive = ours turned right / down.
pub fn view_error_deg(shift: [f64; 2], height: usize, vfov_deg: f64) -> (f64, f64) {
    let f = height as f64 / 2.0 / (vfov_deg.to_radians() / 2.0).tan();
    (
        -(shift[0] / f).atan().to_degrees(),
        -(shift[1] / f).atan().to_degrees(),
    )
}

/// Ours' vertical FOV implied by `scale` against the reference's.
pub fn implied_fov_deg(scale: f64, vfov_deg: f64) -> f64 {
    2.0 * ((vfov_deg.to_radians() / 2.0).tan() / scale)
        .atan()
        .to_degrees()
}

#[cfg(test)]
#[path = "align_tests.rs"]
mod tests;
