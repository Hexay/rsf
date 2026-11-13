//! `UnityEngine.Random` as the zone / path-finder / throw ports ask for it: one draw per call, at
//! `site` (vanilla's `Type.Method`), so the server can keep per-site streams.

use rsf_ai::rng::UnityRandom;

pub trait Draws {
    /// `Random.Range(float, float)`.
    fn range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    /// `Random.Range(int, int)`.
    fn range_int(&mut self, site: &'static str, min: i32, max: i32) -> i32;
    /// `Random.insideUnitCircle` (two draws).
    fn inside_unit_circle(&mut self, site: &'static str) -> (f32, f32);
}

/// `Random.insideUnitCircle` over one state: native f32, glibc `sinf`/`cosf` on Linux vanilla.
pub fn inside_unit_circle(rng: &mut UnityRandom) -> (f32, f32) {
    let a = rng.range(0.0, 2.0 * std::f32::consts::PI);
    let r = rng.range(0.0, 1.0).sqrt();
    (r * a.cos(), r * a.sin())
}

/// A bare state answers every site (the vector harness, tests).
impl Draws for UnityRandom {
    fn range(&mut self, _site: &'static str, min: f32, max: f32) -> f32 {
        UnityRandom::range(self, min, max)
    }
    fn range_int(&mut self, _site: &'static str, min: i32, max: i32) -> i32 {
        UnityRandom::range_int(self, min, max)
    }
    fn inside_unit_circle(&mut self, _site: &'static str) -> (f32, f32) {
        inside_unit_circle(self)
    }
}
