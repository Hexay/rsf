//! Pass targets as float images, decoded per kind into comparable channels and a display frame
//! (for the existing frame metrics).

use crate::gbuffer;
use crate::img::Frame;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Decode {
    Rgb,
    Alpha,
    Normal,
    Depth,
    Hdr,
    Ldr,
}

/// RGBA f32, row-major, top row first.
#[derive(Debug, Clone)]
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 4]>,
}

impl Img {
    /// EXR (float) or PNG (0..1 as stored).
    pub fn load(path: &Path) -> Result<Self, String> {
        let img = image::open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .into_rgba32f();
        Ok(Self {
            w: img.width() as usize,
            h: img.height() as usize,
            px: img.pixels().map(|p| p.0).collect(),
        })
    }

    /// Area-average resample (RGB and A separately through `Frame::resized`).
    pub fn resized(&self, w: usize, h: usize) -> Img {
        if (w, h) == (self.w, self.h) {
            return self.clone();
        }
        let plane = |f: &dyn Fn(&[f32; 4]) -> [f32; 3]| Frame {
            w: self.w,
            h: self.h,
            px: self.px.iter().map(f).collect(),
        };
        let rgb = plane(&|p| [p[0], p[1], p[2]]).resized(w, h);
        let a = plane(&|p| [p[3]; 3]).resized(w, h);
        let px = rgb
            .px
            .iter()
            .zip(&a.px)
            .map(|(c, a)| [c[0], c[1], c[2], a[0]])
            .collect();
        Img { w, h, px }
    }
}

/// Eye distance from a reversed-Z device depth; `far` None = Bevy's infinite far plane.
pub fn eye_depth(z: f32, near: f32, far: Option<f32>) -> f32 {
    match far {
        Some(far) => 1.0 / (z * (1.0 / near - 1.0 / far) + 1.0 / far),
        None if z > 0.0 => near / z,
        None => f32::INFINITY,
    }
}

/// Named channels of one decoded target.
pub fn channels(img: &Img, d: Decode, depth: (f32, Option<f32>)) -> Vec<(&'static str, Vec<f32>)> {
    let pick = |i: usize| img.px.iter().map(|p| p[i]).collect::<Vec<_>>();
    match d {
        Decode::Rgb | Decode::Hdr | Decode::Ldr => {
            vec![("r", pick(0)), ("g", pick(1)), ("b", pick(2))]
        }
        Decode::Alpha => vec![("a", pick(3))],
        Decode::Normal => {
            let n: Vec<[f32; 3]> = img
                .px
                .iter()
                .map(|p| gbuffer::decode_rt2(*p).unwrap_or([0.0; 3]))
                .collect();
            ["x", "y", "z"]
                .into_iter()
                .enumerate()
                .map(|(i, name)| (name, n.iter().map(|v| v[i]).collect()))
                .collect()
        }
        Decode::Depth => vec![(
            "eye_m",
            img.px
                .iter()
                .map(|p| eye_depth(p[0], depth.0, depth.1))
                .collect(),
        )],
    }
}

fn srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// A display frame (sRGB-encoded 0..1) for SSIM/edges/alignment. `hdr_scale` maps HDR to
/// Reinhard input; both sides of a pass use the same scale so exposure differences survive.
pub fn display(img: &Img, d: Decode, depth: (f32, Option<f32>), hdr_scale: f32) -> Frame {
    let far = depth.1.unwrap_or(2000.0).min(2000.0);
    let px = img
        .px
        .iter()
        .map(|p| match d {
            Decode::Rgb => [srgb(p[0]), srgb(p[1]), srgb(p[2])],
            Decode::Alpha => [p[3]; 3],
            Decode::Ldr => [p[0], p[1], p[2]],
            Decode::Hdr => [0, 1, 2].map(|i| {
                let x = p[i].max(0.0) * hdr_scale;
                srgb(x / (1.0 + x))
            }),
            Decode::Normal => {
                gbuffer::decode_rt2(*p).map_or([0.0; 3], |n| n.map(|v| v * 0.5 + 0.5))
            }
            Decode::Depth => {
                let e = eye_depth(p[0], depth.0, depth.1).min(far);
                [((e / depth.0).max(1.0).ln() / (far / depth.0).ln()).clamp(0.0, 1.0); 3]
            }
        })
        .collect();
    Frame {
        w: img.w,
        h: img.h,
        px,
    }
}

/// Mean linear luminance (for the shared HDR display scale).
pub fn mean_luma(img: &Img) -> f32 {
    let s: f64 = img
        .px
        .iter()
        .map(|p| f64::from(0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]).max(0.0))
        .sum();
    (s / img.px.len().max(1) as f64) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eye_depth_matches_unity_and_bevy() {
        assert!((eye_depth(1.0, 0.2, Some(1500.0)) - 0.2).abs() < 1e-5);
        assert!((eye_depth(0.0, 0.2, Some(1500.0)) - 1500.0).abs() < 1e-2);
        assert!((eye_depth(0.01, 0.1, None) - 10.0).abs() < 1e-4);
        assert!(eye_depth(0.0, 0.1, None).is_infinite());
    }
}
