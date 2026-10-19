//! Geometric alignment of ours against the reference, on Sobel gradient magnitude (structure,
//! not brightness): a global similarity warp `ours(c + s·(p − c) + d) ≈ ref(p)` (c = centre) and
//! per-tile residual shifts. Scale ≠ 1 means a FOV mismatch, a uniform shift a view-angle
//! mismatch, tile shifts that disagree a camera-position mismatch (parallax).

use crate::img::{Plane, half_mask};

/// Pixel region `[x0, y0, x1, y1)`.
type Region = [usize; 4];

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

const TILE_COLS: usize = 4;
const TILE_ROWS: usize = 3;
/// A tile's peak must stand this far above its search neighbourhood's mean NCC.
const TILE_MIN_MARGIN: f64 = 0.25;
/// Tile search radius at quarter resolution (±48 px at full).
const TILE_RADIUS: i32 = 12;

struct Level {
    a: Plane,
    b: Plane,
    mask: Vec<bool>,
}

/// Gradient NCC of `a` against `b` warped by (scale, shift) about the centre, over `region`.
fn ncc(l: &Level, s: f64, d: [f64; 2], r: Region) -> f64 {
    let (cx, cy) = (l.a.w as f64 / 2.0, l.a.h as f64 / 2.0);
    let (mut sa, mut sb, mut saa, mut sbb, mut sab, mut n) = (0.0, 0.0, 0.0, 0.0, 0.0, 0usize);
    for y in r[1]..r[3] {
        for x in r[0]..r[2] {
            if !l.mask[y * l.a.w + x] {
                continue;
            }
            let bx = cx + s * (x as f64 - cx) + d[0];
            let by = cy + s * (y as f64 - cy) + d[1];
            if bx < 0.0 || by < 0.0 || bx > (l.b.w - 1) as f64 || by > (l.b.h - 1) as f64 {
                continue;
            }
            let (va, vb) = (
                f64::from(l.a.at(x, y)),
                f64::from(l.b.sample(bx as f32, by as f32)),
            );
            sa += va;
            sb += vb;
            saa += va * va;
            sbb += vb * vb;
            sab += va * vb;
            n += 1;
        }
    }
    let area = (r[2] - r[0]) * (r[3] - r[1]);
    if n * 4 < area || n < 16 {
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
    let mut best = (around, -2.0);
    let (mut sum, mut n) = (0.0, 0usize);
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let d = [around[0] + f64::from(dx), around[1] + f64::from(dy)];
            let v = ncc(l, s, d, r);
            if v > -1.0 {
                sum += v;
                n += 1;
            }
            if v > best.1 {
                best = (d, v);
            }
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
    let mut d1 = [d2[0] * 2.0, d2[1] * 2.0];
    let mut s = 1.0;
    for (lo, hi, step) in [(0.92, 1.08, 0.004), (-0.004, 0.004, 0.001)] {
        let (lo, hi) = if step < 0.002 {
            (s + lo, s + hi)
        } else {
            (lo, hi)
        };
        let mut best = (s, -2.0);
        let mut v = lo;
        while v <= hi + 1e-9 {
            let n = ncc(&l1, v, d1, full(&l1));
            if n > best.1 {
                best = (v, n);
            }
            v += step;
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
    let (tiles, parallax_px) = tile_shifts(&l2, s, [shift[0] / 4.0, shift[1] / 4.0]);
    Alignment {
        shift,
        scale: s,
        parallax_px,
        ncc: best,
        peak_margin: peak2 - mean2,
        tiles,
    }
}

/// Residual shift per tile at quarter resolution (±12 px there, ±48 at full); a tile counts
/// when it has texture and a clear peak.
fn tile_shifts(l: &Level, s: f64, d: [f64; 2]) -> (Vec<[f64; 6]>, f64) {
    let (tw, th) = (l.a.w / TILE_COLS, l.a.h / TILE_ROWS);
    let energy = |r: Region| {
        let mut sum = 0.0;
        for y in r[1]..r[3] {
            for x in r[0]..r[2] {
                sum += f64::from(l.a.at(x, y));
            }
        }
        sum / ((r[2] - r[0]) * (r[3] - r[1])).max(1) as f64
    };
    let global = energy(full(l));
    let mut tiles = Vec::new();
    let mut worst: f64 = 0.0;
    for ty in 0..TILE_ROWS {
        for tx in 0..TILE_COLS {
            let r = [tx * tw, ty * th, (tx + 1) * tw, (ty + 1) * th];
            let (td, peak, mean) = search_shift(l, s, d, TILE_RADIUS, r);
            // Water, sky and other unstable texture give flat surfaces with arbitrary peaks; a
            // best shift on the search boundary is the edge of such a surface, not a match.
            let interior = (td[0] - d[0]).abs() < f64::from(TILE_RADIUS)
                && (td[1] - d[1]).abs() < f64::from(TILE_RADIUS);
            let ok = interior
                && energy(r) > 0.25 * global
                && peak > 0.3
                && peak - mean > TILE_MIN_MARGIN;
            let res = [(td[0] - d[0]) * 4.0, (td[1] - d[1]) * 4.0];
            let px = |v: usize| (v * 4) as f64;
            let (dx, dy) = if ok {
                (res[0], res[1])
            } else {
                (f64::NAN, f64::NAN)
            };
            tiles.push([px(r[0]), px(r[1]), px(r[2]), px(r[3]), dx, dy]);
            if ok {
                worst = worst.max(res[0].hypot(res[1]));
            }
        }
    }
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
mod tests {
    use super::*;

    /// A smooth, aperiodic test pattern; `zoom` scales it about the centre, `off` shifts it.
    fn scene(w: usize, h: usize, zoom: f64, off: [f64; 2]) -> Plane {
        let mut p = Plane::new(w, h);
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        for y in 0..h {
            for x in 0..w {
                let u = (x as f64 - cx - off[0]) / zoom;
                let v = (y as f64 - cy - off[1]) / zoom;
                let f = (u * 0.21).sin() * (v * 0.13).cos()
                    + (u * 0.05 + v * 0.07).sin()
                    + ((u * u + v * v).sqrt() * 0.11).sin();
                p.v[y * w + x] = f as f32;
            }
        }
        crate::edges::sobel(&p)
    }

    #[test]
    fn recovers_shift_and_scale() {
        let (w, h) = (192, 128);
        let mask = vec![true; w * h];
        let a = scene(w, h, 1.0, [0.0, 0.0]);
        let same = align(&a, &a, &mask);
        assert!(
            same.shift[0].abs() < 0.2 && same.shift[1].abs() < 0.2,
            "{same:?}"
        );
        assert!(
            (same.scale - 1.0).abs() < 0.002 && same.parallax_px < 1.0,
            "{same:?}"
        );
        let moved = align(&a, &scene(w, h, 1.0, [6.0, -3.0]), &mask);
        assert!(
            (moved.shift[0] - 6.0).abs() < 0.6 && (moved.shift[1] + 3.0).abs() < 0.6,
            "{moved:?}"
        );
        let zoomed = align(&a, &scene(w, h, 1.04, [0.0, 0.0]), &mask);
        assert!((zoomed.scale - 1.04).abs() < 0.006, "{zoomed:?}");
    }

    #[test]
    fn angle_conversions() {
        let (yaw, pitch) = view_error_deg([0.0, 0.0], 720, 75.0);
        assert_eq!((yaw, pitch), (0.0, 0.0));
        let f = 360.0 / (37.5f64).to_radians().tan();
        let (yaw, _) = view_error_deg([f * 1f64.to_radians().tan(), 0.0], 720, 75.0);
        assert!((yaw + 1.0).abs() < 1e-9, "content right = ours turned left");
        let tan_ratio = (38.5f64.to_radians().tan()) / (37.5f64.to_radians().tan());
        assert!((implied_fov_deg(1.0 / tan_ratio, 75.0) - 77.0).abs() < 1e-9);
    }
}
