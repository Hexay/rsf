//! Rust.Global's position-seeded randoms (`SeedEx`, `SeedRandom`). Seed and Xorshift01 live in
//! rsf-physics (its prefab destroyers draw them); callers outside it come here.

use crate::wide::Wide;

pub use rsf_physics::library::{position_seed as position, seed_value as value};

/// port: SeedRandom.Range(ref uint,float,float)
#[cover]
pub fn range(seed: &mut u32, min: f32, max: f32) -> f32 {
    let v = Wide::load(value(seed));
    (Wide::load(min) + v * (Wide::load(max) - Wide::load(min))).store()
}
