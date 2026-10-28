//! The `.map`'s terrain heights: walking and placement stay on the ground, and the rally is
//! moved out of the water a beach spawn can stand in.

use std::path::Path;

use rsf_physics::Terrain;

use crate::error::{ClientError, Result};

pub fn load(path: &Path) -> Result<Terrain> {
    let err = |e: String| ClientError::Protocol(format!("{}: {e}", path.display()));
    let bytes = std::fs::read(path).map_err(|e| err(e.to_string()))?;
    let map = rustmap_format::parse(&bytes).map_err(|e| err(format!("{e:?}")))?;
    Terrain::from_map(&map).map_err(err)
}

/// Dry and gentle enough to stand, roam and place on: 1.5 m over the sea, under 1.5 m of relief
/// within 8 m.
fn dry(t: &Terrain, x: f32, z: f32) -> bool {
    let h0 = t.height(x, z);
    (1.5..=40.0).contains(&h0)
        && (0..8).all(|k| {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            (t.height(x + 8.0 * a.cos(), z + 8.0 * a.sin()) - h0).abs() < 1.5
        })
}

/// The nearest dry spot to (x, z) within 100 m, on rings 5 m apart; (x, z) itself when dry.
/// Gotcha: vanilla's beach spawns stand in shallow water, and a bot idling there drowns.
pub fn dry_spot(t: &Terrain, x: f32, z: f32) -> Option<(f32, f32)> {
    if dry(t, x, z) {
        return Some((x, z));
    }
    (1..=20).find_map(|ring| {
        let r = ring as f32 * 5.0;
        (0..24)
            .map(|k| k as f32 * std::f32::consts::TAU / 24.0)
            .map(|a| (x + r * a.cos(), z + r * a.sin()))
            .find(|(px, pz)| dry(t, *px, *pz))
    })
}
