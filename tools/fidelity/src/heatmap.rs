//! Diagnostic images: ΔE and SSIM heatmaps, edge overlay, masks greyed out.

use crate::img::Plane;
use image::{Rgb, RgbImage};

/// ΔE00 at which the ramp saturates.
pub const DE_FULL_SCALE: f32 = 30.0;

/// Black -> blue -> red -> yellow -> white.
fn ramp(t: f32) -> [u8; 3] {
    const STOPS: [[f32; 3]; 5] = [
        [0.0, 0.0, 0.0],
        [0.1, 0.1, 0.8],
        [0.85, 0.1, 0.1],
        [1.0, 0.85, 0.0],
        [1.0, 1.0, 1.0],
    ];
    let t = t.clamp(0.0, 1.0) * 4.0;
    let i = (t.floor() as usize).min(3);
    let f = t - i as f32;
    let (a, b) = (STOPS[i], STOPS[i + 1]);
    [0, 1, 2].map(|c| ((a[c] + (b[c] - a[c]) * f) * 255.0) as u8)
}

fn paint(p: &Plane, mask: &[bool], value: impl Fn(f32) -> f32) -> RgbImage {
    RgbImage::from_fn(p.w as u32, p.h as u32, |x, y| {
        let i = y as usize * p.w + x as usize;
        if mask[i] {
            Rgb(ramp(value(p.v[i])))
        } else {
            Rgb([60, 60, 60])
        }
    })
}

pub fn delta_e(de: &Plane, mask: &[bool]) -> RgbImage {
    paint(de, mask, |v| v / DE_FULL_SCALE)
}

/// Dissimilarity (1 - SSIM), saturating at 1.
pub fn ssim(map: &Plane, mask: &[bool]) -> RgbImage {
    paint(map, mask, |v| 1.0 - v)
}

/// Reference edges red, ours green, both yellow.
pub fn edges(w: usize, h: usize, reference: &[bool], ours: &[bool], mask: &[bool]) -> RgbImage {
    RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let i = y as usize * w + x as usize;
        Rgb(match (mask[i], reference[i], ours[i]) {
            (false, _, _) => [60, 60, 60],
            (_, true, true) => [255, 230, 0],
            (_, true, false) => [230, 30, 30],
            (_, false, true) => [30, 220, 30],
            _ => [0, 0, 0],
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_ends_and_masking() {
        assert_eq!(ramp(0.0), [0, 0, 0]);
        assert_eq!(ramp(1.0), [255, 255, 255]);
        let p = Plane {
            w: 2,
            h: 1,
            v: vec![0.0, 30.0],
        };
        let img = delta_e(&p, &[true, false]);
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0]);
        assert_eq!(img.get_pixel(1, 0).0, [60, 60, 60]);
    }
}
