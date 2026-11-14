//! BoatAI's context steering: eight directions round the up axis, an interest and a danger map
//! each frame (`_bufferContext`), blurred, and the best `interest − danger` slot.

use std::sync::OnceLock;

use rsf_physics::{Vec3, v3};

use crate::math::unity;

const RESOLUTION: usize = 8;

/// `_bufferContext`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context {
    pub interest: [f32; RESOLUTION],
    pub danger: [f32; RESOLUTION],
}

/// port: BoatAI.InitialiseContextMaps — `AngleAxis(i * 45, up) * forward`.
#[crate::probe::hit]
pub fn directions() -> &'static [Vec3; RESOLUTION] {
    static DIRS: OnceLock<[Vec3; RESOLUTION]> = OnceLock::new();
    DIRS.get_or_init(|| std::array::from_fn(|i| unity::rotate(unity::angle_axis(i as f32 * 45.0, Vec3::UP), unity::FORWARD)))
}

/// port: BoatAI.GetContextIndex
#[crate::probe::hit]
fn index_of(dir: Vec3) -> usize {
    let mut n = unity::normalized_v(dir);
    n.y = 0.0;
    let (mut best, mut at) = (f32::NEG_INFINITY, 0);
    for (i, d) in directions().iter().enumerate() {
        let dot = unity::dot_v(n, *d);
        if dot > best {
            (best, at) = (dot, i);
        }
    }
    at
}

fn add(map: &mut [f32; RESOLUTION], dir: Vec3, strength: f32, spread: i32) {
    let at = index_of(dir) as i32;
    for i in -spread..=spread {
        let slot = (at + i + RESOLUTION as i32).rem_euclid(RESOLUTION as i32) as usize;
        let falloff = 1.0 - i.abs() as f32 / (spread + 1) as f32;
        map[slot] += strength * falloff;
    }
}

impl Context {
    /// port: BoatAI.AddContextInterest
    #[crate::probe::hit]
    pub fn interest(&mut self, dir: Vec3, strength: f32, spread: i32) {
        add(&mut self.interest, dir, strength, spread);
    }

    /// port: BoatAI.AddContextDanger
    #[crate::probe::hit]
    pub fn danger(&mut self, dir: Vec3, strength: f32, spread: i32) {
        add(&mut self.danger, dir, strength, spread);
    }

    /// port: BoatAI.BlurContext (one pass)
    #[crate::probe::hit]
    fn blur(&mut self) {
        let n = RESOLUTION;
        let avg = |m: &[f32; RESOLUTION], k: usize| (m[(k + n - 1) % n] + m[k] + m[(k + 1) % n]) / 3.0;
        let (i, d) = (std::array::from_fn(|k| avg(&self.interest, k)), std::array::from_fn(|k| avg(&self.danger, k)));
        (self.interest, self.danger) = (i, d);
    }

    /// port: BoatAI.GetBestContextDirection — blurs in place; a slot must beat the best by 0.05
    /// (in double); zero when nothing scores above 0.01.
    #[crate::probe::hit]
    pub fn best_direction(&mut self) -> Vec3 {
        self.blur();
        let (mut best, mut at) = (f32::MIN, None);
        for k in 0..RESOLUTION {
            let score = self.interest[k] - self.danger[k];
            if f64::from(score) > f64::from(best) + 0.05 {
                (best, at) = (score, Some(k));
            }
        }
        match at {
            Some(k) if best > 0.01 => directions()[k],
            _ => v3(0.0, 0.0, 0.0),
        }
    }
}

/// port: BoatAI.GetSteerToTarget — the target's local x, negated and clamped; full lock behind.
#[crate::probe::hit]
pub fn steer_to(pos: Vec3, rot: rsf_physics::Quat, target: Vec3) -> f32 {
    let local = unity::rotate(unity::inverse(rot), target - pos);
    let mut s = (-local.x).clamp(-1.0, 1.0);
    if local.z < 0.0 {
        s = if s >= 0.0 { 1.0 } else { -1.0 };
    }
    s
}

/// `Vector3Ex.Distance2D`
pub fn distance_2d(a: Vec3, b: Vec3) -> f32 {
    let (x, z) = (a.x - b.x, a.z - b.z);
    (x * x + z * z).sqrt()
}
