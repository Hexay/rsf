//! Sobel edges and their overlap: each frame keeps its strongest [`EDGE_FRACTION`] of gradient
//! magnitudes (a per-frame threshold, so exposure alone does not move edges), and an edge pixel
//! counts as matched when the other frame has one within one pixel.

use crate::img::Plane;

/// Share of compared pixels marked as edges in each frame.
pub const EDGE_FRACTION: f32 = 0.08;

/// Sobel gradient magnitude; the one-pixel border is zero.
pub fn sobel(p: &Plane) -> Plane {
    let mut out = Plane::new(p.w, p.h);
    for y in 1..p.h.saturating_sub(1) {
        for x in 1..p.w.saturating_sub(1) {
            let a =
                |dx: isize, dy: isize| p.at((x as isize + dx) as usize, (y as isize + dy) as usize);
            let gx = a(1, -1) + 2.0 * a(1, 0) + a(1, 1) - a(-1, -1) - 2.0 * a(-1, 0) - a(-1, 1);
            let gy = a(-1, 1) + 2.0 * a(0, 1) + a(1, 1) - a(-1, -1) - 2.0 * a(0, -1) - a(1, -1);
            out.v[y * p.w + x] = gx.hypot(gy);
        }
    }
    out
}

/// The strongest `fraction` of compared pixels; nothing below a small floor (flat frames).
pub fn edge_map(grad: &Plane, mask: &[bool], fraction: f32) -> Vec<bool> {
    let mut vals: Vec<f32> = grad
        .v
        .iter()
        .zip(mask)
        .filter(|(_, m)| **m)
        .map(|(v, _)| *v)
        .collect();
    if vals.is_empty() {
        return vec![false; grad.v.len()];
    }
    let k = ((vals.len() as f32 * (1.0 - fraction)) as usize).min(vals.len() - 1);
    let (_, t, _) = vals.select_nth_unstable_by(k, f32::total_cmp);
    let t = t.max(0.02);
    grad.v
        .iter()
        .zip(mask)
        .map(|(v, m)| *m && *v >= t)
        .collect()
}

fn dilate(e: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = vec![false; e.len()];
    for y in 0..h {
        for x in 0..w {
            if !e[y * w + x] {
                continue;
            }
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    out[yy * w + xx] = true;
                }
            }
        }
    }
    out
}

/// (precision, recall, F1) of `test` edges against `reference` edges, 1 px tolerance.
pub fn overlap(reference: &[bool], test: &[bool], w: usize, h: usize) -> (f64, f64, f64) {
    let (rd, td) = (dilate(reference, w, h), dilate(test, w, h));
    let frac = |src: &[bool], near: &[bool]| {
        let n = src.iter().filter(|v| **v).count();
        let hit = src.iter().zip(near).filter(|(s, n)| **s && **n).count();
        if n == 0 { 1.0 } else { hit as f64 / n as f64 }
    };
    let precision = frac(test, &rd);
    let recall = frac(reference, &td);
    let f1 = if precision + recall == 0.0 {
        0.0
    } else {
        2.0 * precision * recall / (precision + recall)
    };
    (precision, recall, f1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn squares(w: usize, h: usize, shift: usize) -> Plane {
        let mut p = Plane::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let on = ((x + shift) / 8 + usize::from(y > h / 2)).is_multiple_of(2);
                p.v[y * w + x] = if on { 0.9 } else { 0.1 };
            }
        }
        p
    }

    #[test]
    fn same_edges_match_and_shifted_ones_do_not() {
        let (w, h) = (64, 48);
        let mask = vec![true; w * h];
        let a = edge_map(&sobel(&squares(w, h, 0)), &mask, EDGE_FRACTION);
        let (_, _, f1) = overlap(&a, &a, w, h);
        assert!((f1 - 1.0).abs() < 1e-9);
        let b = edge_map(&sobel(&squares(w, h, 4)), &mask, EDGE_FRACTION);
        let (_, _, f1) = overlap(&a, &b, w, h);
        assert!(f1 < 0.6, "{f1}");
    }
}
