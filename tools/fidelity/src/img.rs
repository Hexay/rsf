//! Frames as f32 planes: PNG in/out, resampling to a common size, masks, luma.

use image::{ImageBuffer, Rgb, RgbImage};
use std::path::Path;

/// sRGB-encoded RGB in 0..1, row-major.
#[derive(Clone, Debug)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 3]>,
}

/// One f32 per pixel.
#[derive(Clone, Debug)]
pub struct Plane {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

impl Plane {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            v: vec![0.0; w * h],
        }
    }

    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.v[y * self.w + x]
    }

    /// Bilinear sample, clamped to the edge.
    pub fn sample(&self, x: f32, y: f32) -> f32 {
        self.sample_rows(x, self.rows_at(y))
    }

    /// The vertical half of [`Self::sample`] at `y`: (row 0, row 1, weight of row 1).
    pub fn rows_at(&self, y: f32) -> (usize, usize, f32) {
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let y0 = y.floor() as usize;
        (y0, (y0 + 1).min(self.h - 1), y - y0 as f32)
    }

    /// [`Self::sample`] with the rows from [`Self::rows_at`] (hoisted out of a scanline).
    pub fn sample_rows(&self, x: f32, (y0, y1, fy): (usize, usize, f32)) -> f32 {
        let x = x.clamp(0.0, (self.w - 1) as f32);
        let x0 = x.floor() as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let fx = x - x0 as f32;
        let top = self.at(x0, y0) * (1.0 - fx) + self.at(x1, y0) * fx;
        let bottom = self.at(x0, y1) * (1.0 - fx) + self.at(x1, y1) * fx;
        top * (1.0 - fy) + bottom * fy
    }

    /// Box-filtered half size (odd edges dropped).
    pub fn half(&self) -> Plane {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut out = Plane::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let s = self.at(2 * x, 2 * y)
                    + self.at(2 * x + 1, 2 * y)
                    + self.at(2 * x, 2 * y + 1)
                    + self.at(2 * x + 1, 2 * y + 1);
                out.v[y * w + x] = s * 0.25;
            }
        }
        out
    }
}

impl Frame {
    pub fn load(path: &Path) -> Result<Self, String> {
        let img = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self::from_rgb8(&img.to_rgb8()))
    }

    pub fn from_rgb8(img: &RgbImage) -> Self {
        let px = img
            .pixels()
            .map(|p| p.0.map(|c| f32::from(c) / 255.0))
            .collect();
        Self {
            w: img.width() as usize,
            h: img.height() as usize,
            px,
        }
    }

    pub fn to_rgb8(&self) -> RgbImage {
        ImageBuffer::from_fn(self.w as u32, self.h as u32, |x, y| {
            let p = self.px[y as usize * self.w + x as usize];
            Rgb(p.map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8))
        })
    }

    /// Area-average resample to `w` x `h` (identity when the size already matches).
    pub fn resized(&self, w: usize, h: usize) -> Frame {
        if (w, h) == (self.w, self.h) {
            return self.clone();
        }
        let (sx, sy) = (self.w as f32 / w as f32, self.h as f32 / h as f32);
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            let (y0, y1) = (y as f32 * sy, (y + 1) as f32 * sy);
            for x in 0..w {
                let (x0, x1) = (x as f32 * sx, (x + 1) as f32 * sx);
                px.push(self.area_mean(x0, x1, y0, y1));
            }
        }
        Frame { w, h, px }
    }

    fn area_mean(&self, x0: f32, x1: f32, y0: f32, y1: f32) -> [f32; 3] {
        let mut acc = [0.0f32; 3];
        let mut total = 0.0;
        let ys = y0.floor() as usize..(y1.ceil() as usize).min(self.h);
        for yy in ys {
            let wy = (y1.min(yy as f32 + 1.0) - y0.max(yy as f32)).max(0.0);
            for xx in x0.floor() as usize..(x1.ceil() as usize).min(self.w) {
                let wx = (x1.min(xx as f32 + 1.0) - x0.max(xx as f32)).max(0.0);
                let p = self.px[yy * self.w + xx];
                for c in 0..3 {
                    acc[c] += p[c] * wx * wy;
                }
                total += wx * wy;
            }
        }
        acc.map(|a| a / total.max(1e-9))
    }

    /// Zoomed by `k` about the centre (bilinear): `out(p) = self(c + (p − c) / k)`. Pixels that
    /// sample outside this frame are false in the returned validity mask.
    pub fn zoomed(&self, k: f32) -> (Frame, Vec<bool>) {
        let (cx, cy) = (self.w as f32 / 2.0, self.h as f32 / 2.0);
        let mut px = Vec::with_capacity(self.px.len());
        let mut valid = Vec::with_capacity(self.px.len());
        for y in 0..self.h {
            for x in 0..self.w {
                let sx = cx + (x as f32 + 0.5 - cx) / k - 0.5;
                let sy = cy + (y as f32 + 0.5 - cy) / k - 0.5;
                let inside = sx >= 0.0
                    && sy >= 0.0
                    && sx <= (self.w - 1) as f32
                    && sy <= (self.h - 1) as f32;
                valid.push(inside);
                px.push(self.sample(sx, sy));
            }
        }
        (
            Frame {
                w: self.w,
                h: self.h,
                px,
            },
            valid,
        )
    }

    /// Bilinear RGB sample, clamped to the edge.
    fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let x = x.clamp(0.0, (self.w - 1) as f32);
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.px[y * self.w + x];
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        [0, 1, 2].map(|i| {
            let top = a[i] * (1.0 - fx) + b[i] * fx;
            let bottom = c[i] * (1.0 - fx) + d[i] * fx;
            top * (1.0 - fy) + bottom * fy
        })
    }

    /// Rec. 709 luma of the encoded values (what SSIM and edges look at).
    pub fn luma(&self) -> Plane {
        Plane {
            w: self.w,
            h: self.h,
            v: self
                .px
                .iter()
                .map(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2])
                .collect(),
        }
    }
}

/// True = compared. Rects are `[x, y, w, h]` fractions of the frame.
pub fn mask(w: usize, h: usize, rects: &[[f32; 4]]) -> Vec<bool> {
    let mut m = vec![true; w * h];
    for r in rects {
        let x0 = (r[0] * w as f32).floor() as usize;
        let y0 = (r[1] * h as f32).floor() as usize;
        let x1 = (((r[0] + r[2]) * w as f32).ceil() as usize).min(w);
        let y1 = (((r[1] + r[3]) * h as f32).ceil() as usize).min(h);
        for y in y0..y1 {
            m[y * w + x0..y * w + x1].fill(false);
        }
    }
    m
}

/// Half-size mask: a cell is compared only if all four of its pixels are.
pub fn half_mask(m: &[bool], w: usize, h: usize) -> Vec<bool> {
    let (hw, hh) = (w / 2, h / 2);
    let mut out = vec![false; hw * hh];
    for y in 0..hh {
        for x in 0..hw {
            let i = 2 * y * w + 2 * x;
            out[y * hw + x] = m[i] && m[i + 1] && m[i + w] && m[i + w + 1];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_keeps_means_and_masks_cover_rects() {
        let f = Frame {
            w: 4,
            h: 2,
            px: (0..8).map(|i| [i as f32 / 8.0; 3]).collect(),
        };
        let r = f.resized(2, 1);
        assert!((r.px[0][0] - (0.0 + 1.0 + 4.0 + 5.0) / 32.0).abs() < 1e-6);
        let m = mask(10, 10, &[[0.0, 0.5, 1.0, 0.5]]);
        assert_eq!(m.iter().filter(|v| !**v).count(), 50);
        assert_eq!(half_mask(&m, 10, 10).iter().filter(|v| **v).count(), 10);
        let p = Plane {
            w: 2,
            h: 1,
            v: vec![0.0, 1.0],
        };
        assert!((p.sample(0.25, 0.0) - 0.25).abs() < 1e-6);
        let (same, valid) = f.zoomed(1.0);
        assert!(same.px == f.px && valid.iter().all(|v| *v));
        let (_, valid) = f.zoomed(0.5);
        assert!(
            valid.iter().any(|v| !*v),
            "zooming out leaves uncovered borders"
        );
    }
}
