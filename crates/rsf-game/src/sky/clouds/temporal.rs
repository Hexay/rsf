//! Vanilla's temporal cloud path (docs/archive/il2cpp/clouds-temporal.md): the cloud image is the
//! viewport scaled by quality and rounded up to a multiple of 4; each frame the march covers one
//! texel of every 4x4 block (offset table below) and the upscale kernel reprojects the rest from
//! last frame's image.

use bevy::math::{IVec2, Mat4, UVec2, Vec2};

/// `_SizeDivisor` with temporal on.
pub const BLOCKS: u32 = 4;
/// Low-quality cloud resolution scale (Low/Medium 0.5, High 0.75, Ultra 1); the captured client
/// ran Low (`STEP_COUNT`).
const QUALITY_SCALE: f32 = 0.5;
const MAX_AXIS: u32 = 4096;
/// The block offsets (x, y) in frame order (VolumeClouds static table).
const OFFSETS: [(i32, i32); 16] = [
    (0, 1), (3, 2), (0, 2), (1, 1), (0, 0), (1, 3), (1, 0), (1, 2),
    (2, 3), (2, 2), (3, 1), (0, 3), (2, 0), (3, 3), (2, 1), (3, 0),
];

/// The full cloud image (`_OutputImageSize`, the upscale's output) for a viewport.
pub fn full_size(viewport: UVec2) -> UVec2 {
    let v = viewport.max(UVec2::ONE);
    let big = v.max_element().min(MAX_AXIS) as f32;
    let aspect = v.x as f32 / v.y as f32;
    let (w, h) = if v.x >= v.y { (big, (big / aspect).max(1.0)) } else { ((big * aspect).max(1.0), big) };
    let axis = |n: f32| ((n * QUALITY_SCALE).ceil() as u32).max(1).next_multiple_of(BLOCKS);
    UVec2::new(axis(w), axis(h))
}

/// The march target: one texel per block.
pub fn low_size(full: UVec2) -> UVec2 {
    full / BLOCKS
}

fn xorshift(mut x: u32) -> u32 {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x
}

/// One frame's temporal inputs.
#[derive(Clone, Copy, Debug)]
pub struct TemporalFrame {
    pub block: IVec2,
    pub blue_noise: Vec2,
    pub first: bool,
    /// Last frame's GPU view-projection (this frame's on the first).
    pub reprojection: Mat4,
}

pub struct Temporal {
    index: usize,
    noise: u32,
    prev_view_proj: Option<Mat4>,
    size: UVec2,
}

impl Temporal {
    /// `seed` stands in for vanilla's per-launch `Random.Range(1, int.MaxValue)`.
    pub fn new(seed: u32) -> Self {
        Self { index: 0, noise: seed.max(1), prev_view_proj: None, size: UVec2::ZERO }
    }

    /// This frame's inputs, then advances to the next frame. A new `size` restarts the history.
    pub fn frame(&mut self, size: UVec2, view_proj: Mat4) -> TemporalFrame {
        if size != self.size {
            self.size = size;
            self.prev_view_proj = None;
        }
        let first = self.prev_view_proj.is_none();
        let (x, y) = OFFSETS[self.index];
        let a = xorshift(self.noise);
        self.noise = xorshift(a);
        let unit = |s: u32| s as f32 * (1.0 / 4294967296.0);
        let f = TemporalFrame {
            block: IVec2::new(x, y),
            blue_noise: Vec2::new(unit(a), unit(self.noise)),
            first,
            reprojection: self.prev_view_proj.unwrap_or(view_proj),
        };
        self.index = (self.index + 1) % OFFSETS.len();
        self.prev_view_proj = Some(view_proj);
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match_the_captured_client() {
        let full = full_size(UVec2::new(1366, 768));
        assert_eq!(full, UVec2::new(684, 384));
        assert_eq!(low_size(full), UVec2::new(171, 96));
    }

    #[test]
    fn blocks_cycle_and_history_follows_the_camera() {
        let mut t = Temporal::new(7);
        let (a, b) = (Mat4::from_scale(bevy::math::Vec3::splat(2.0)), Mat4::IDENTITY);
        let f0 = t.frame(UVec2::new(8, 8), a);
        assert!(f0.first && f0.reprojection == a && f0.block == IVec2::new(0, 1));
        let f1 = t.frame(UVec2::new(8, 8), b);
        assert!(!f1.first && f1.reprojection == a && f1.block == IVec2::new(3, 2));
        assert!(f0.blue_noise != f1.blue_noise && (0.0..1.0).contains(&f1.blue_noise.x));
        assert!(t.frame(UVec2::new(16, 8), b).first, "resize restarts history");
    }
}
