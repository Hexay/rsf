//! Per-tile shifts on a 4x3 grid and a robust similarity fit over them. The global warp follows
//! the largest group of tiles that agree, so near content displaced by parallax (grass a few
//! metres away moves ten times more than the hill behind it) cannot drag the scale or shift.

use crate::align::{Level, Region, ncc};
use rayon::prelude::*;

pub const TILE_COLS: usize = 4;
pub const TILE_ROWS: usize = 3;
/// A tile's peak must stand this far above the mean NCC of its ±`TILE_RADIUS` neighbourhood.
const TILE_MIN_MARGIN: f64 = 0.25;
/// Peak neighbourhood, level pixels (quarter resolution: ±48 px at full).
pub const TILE_RADIUS: i32 = 12;
/// A tile agrees with a warp when its shift is within this many level pixels of the prediction.
const INLIER_TOL: f64 = 1.5;
/// Largest |scale − 1| a tile fit may imply (the global scale search's range).
const MAX_K: f64 = 0.08;

#[derive(Debug, Clone)]
pub struct Tile {
    pub r: Region,
    /// Best shift (level px, absolute) when the tile has texture and a clear interior peak.
    pub shift: Option<[f64; 2]>,
    energy: f64,
}

impl Tile {
    fn centre(&self) -> [f64; 2] {
        [
            (self.r[0] + self.r[2]) as f64 / 2.0,
            (self.r[1] + self.r[3]) as f64 / 2.0,
        ]
    }
}

/// Similarity warp over tiles: a tile centred at `u` from the frame centre shifts by `d + k·u`.
#[derive(Debug, Clone)]
pub struct Fit {
    pub d: [f64; 2],
    pub k: f64,
    /// Per tile: measured and agreeing with this fit.
    pub inliers: Vec<bool>,
}

fn mean_energy(l: &Level, r: Region) -> f64 {
    let mut sum = 0.0;
    for y in r[1]..r[3] {
        for x in r[0]..r[2] {
            sum += f64::from(l.a.at(x, y));
        }
    }
    sum / ((r[2] - r[0]) * (r[3] - r[1])).max(1) as f64
}

/// Each tile's shift under scale `s`, searched within `wide` of `centre` (level px). A peak counts
/// when it is strictly inside the window, textured, and stands out of its own neighbourhood:
/// water and sky give flat surfaces whose maxima sit on the window's edge.
pub fn measure_tiles(l: &Level, s: f64, centre: [f64; 2], wide: i32) -> Vec<Tile> {
    let (tw, th) = (l.a.w / TILE_COLS, l.a.h / TILE_ROWS);
    let global = mean_energy(l, [0, 0, l.a.w, l.a.h]);
    let side = (2 * wide + 1) as usize;
    let mut tiles = Vec::with_capacity(TILE_COLS * TILE_ROWS);
    for ty in 0..TILE_ROWS {
        for tx in 0..TILE_COLS {
            let r = [tx * tw, ty * th, (tx + 1) * tw, (ty + 1) * th];
            let energy = mean_energy(l, r);
            let grid: Vec<f64> = (0..side * side)
                .into_par_iter()
                .map(|i| {
                    let (dx, dy) = ((i % side) as i32 - wide, (i / side) as i32 - wide);
                    ncc(l, s, [centre[0] + f64::from(dx), centre[1] + f64::from(dy)], r)
                })
                .collect();
            let mut best = (0usize, -2.0);
            for (i, &v) in grid.iter().enumerate() {
                if v > best.1 {
                    best = (i, v);
                }
            }
            let (px, py) = (best.0 % side, best.0 / side);
            let interior = px > 0 && py > 0 && px < side - 1 && py < side - 1;
            let ok = interior
                && energy > 0.25 * global
                && best.1 > 0.3
                && best.1 - neighbourhood_mean(&grid, side, px, py) > TILE_MIN_MARGIN;
            let shift = ok.then(|| {
                [
                    centre[0] + (px as i32 - wide) as f64,
                    centre[1] + (py as i32 - wide) as f64,
                ]
            });
            tiles.push(Tile { r, shift, energy });
        }
    }
    tiles
}

fn neighbourhood_mean(grid: &[f64], side: usize, px: usize, py: usize) -> f64 {
    let rad = TILE_RADIUS as usize;
    let (mut sum, mut n) = (0.0, 0usize);
    for y in py.saturating_sub(rad)..=(py + rad).min(side - 1) {
        for x in px.saturating_sub(rad)..=(px + rad).min(side - 1) {
            let v = grid[y * side + x];
            if v > -1.0 {
                sum += v;
                n += 1;
            }
        }
    }
    if n == 0 { 0.0 } else { sum / n as f64 }
}

/// A tile's offset from the frame centre and its shift.
type Point = ([f64; 2], [f64; 2]);

/// Least squares `t = d + k·u` over the chosen tiles.
fn solve(pts: &[Point]) -> ([f64; 2], f64) {
    let n = pts.len() as f64;
    let mean = |f: &dyn Fn(&Point) -> f64| pts.iter().map(f).sum::<f64>() / n;
    let (ux, uy) = (mean(&|p| p.0[0]), mean(&|p| p.0[1]));
    let (tx, ty) = (mean(&|p| p.1[0]), mean(&|p| p.1[1]));
    let (mut num, mut den) = (0.0, 0.0);
    for (u, t) in pts {
        let (du, dv) = (u[0] - ux, u[1] - uy);
        num += (t[0] - tx) * du + (t[1] - ty) * dv;
        den += du * du + dv * dv;
    }
    let k = if den > 1e-9 { num / den } else { 0.0 };
    ([tx - k * ux, ty - k * uy], k)
}

/// Residual (level px) of each measured tile against `d + k·u`; None = not measured.
pub fn residuals(tiles: &[Tile], c: [f64; 2], d: [f64; 2], k: f64) -> Vec<Option<[f64; 2]>> {
    tiles
        .iter()
        .map(|t| {
            t.shift.map(|s| {
                let u = t.centre();
                [s[0] - d[0] - k * (u[0] - c[0]), s[1] - d[1] - k * (u[1] - c[1])]
            })
        })
        .collect()
}

/// RANSAC over single tiles (k = 0) and tile pairs: the model most tiles agree with (ties: the
/// more textured group), refitted on its inliers. None when no tile was measured.
pub fn robust_fit(tiles: &[Tile], c: [f64; 2]) -> Option<Fit> {
    let measured: Vec<usize> = (0..tiles.len())
        .filter(|&i| tiles[i].shift.is_some())
        .collect();
    let point = |i: usize| {
        let u = tiles[i].centre();
        ([u[0] - c[0], u[1] - c[1]], tiles[i].shift.unwrap_or_default())
    };
    let score = |d: [f64; 2], k: f64| {
        let inl: Vec<bool> = residuals(tiles, c, d, k)
            .iter()
            .map(|r| r.is_some_and(|r| r[0].hypot(r[1]) <= INLIER_TOL))
            .collect();
        let energy: f64 = (0..tiles.len())
            .filter(|&i| inl[i])
            .map(|i| tiles[i].energy)
            .sum();
        (inl.iter().filter(|v| **v).count(), energy, inl)
    };
    let mut models: Vec<([f64; 2], f64)> = measured.iter().map(|&i| (point(i).1, 0.0)).collect();
    for (a, &i) in measured.iter().enumerate() {
        for &j in &measured[a + 1..] {
            models.push(solve(&[point(i), point(j)]));
        }
    }
    let mut best: Option<(usize, f64, Vec<bool>)> = None;
    for (d, k) in models.into_iter().filter(|m| m.1.abs() <= MAX_K) {
        let s = score(d, k);
        if best
            .as_ref()
            .is_none_or(|b| (s.0, s.1) > (b.0, b.1))
        {
            best = Some(s);
        }
    }
    let (_, _, inl) = best?;
    let pts: Vec<_> = (0..tiles.len()).filter(|&i| inl[i]).map(point).collect();
    let (d, k) = solve(&pts);
    let (d, k) = if k.abs() <= MAX_K { (d, k) } else { (solve(&pts[..1]).0, 0.0) };
    let inliers = score(d, k).2;
    Some(Fit { d, k, inliers })
}
