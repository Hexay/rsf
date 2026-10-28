//! The `.map`'s terrain as the bots use it: heights for walking and placement, and dry, gentle
//! rally spots.

use std::path::Path;

use rsf_physics::Terrain;

use crate::error::{ClientError, Result};

pub struct Ground {
    pub terrain: Terrain,
}

pub fn load(path: &Path) -> Result<Ground> {
    let err = |e: String| ClientError::Protocol(format!("{}: {e}", path.display()));
    let bytes = std::fs::read(path).map_err(|e| err(e.to_string()))?;
    let map = rustmap_format::parse(&bytes).map_err(|e| err(format!("{e:?}")))?;
    from_map(&map).map_err(err)
}

pub fn from_map(map: &rustmap_format::Map) -> std::result::Result<Ground, String> {
    Ok(Ground { terrain: Terrain::from_map(map)? })
}

impl Ground {
    pub fn height(&self, x: f32, z: f32) -> f32 {
        self.terrain.height(x, z)
    }

    /// Dry and gentle: 1.5 m over the sea, 2 cm to 1.5 m of relief within 8 m. Dead flat is a
    /// monument's or road's levelled pad, whose meshes the walk cannot see.
    pub fn standable(&self, x: f32, z: f32) -> bool {
        (1.5..=40.0).contains(&self.height(x, z)) && (0.02..1.5).contains(&self.relief(x, z))
    }

    /// The largest height difference to a point 8 m away, m.
    pub fn relief(&self, x: f32, z: f32) -> f32 {
        let h0 = self.height(x, z);
        (0..8)
            .map(|k| {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                (self.height(x + 8.0 * a.cos(), z + 8.0 * a.sin()) - h0).abs()
            })
            .fold(0.0_f32, f32::max)
    }

    /// The nearest standable spot to (x, z) within 300 m, on rings 10 m apart.
    /// Gotcha: vanilla's beach spawns stand in shallow water, and a bot idling there drowns.
    pub fn rally_near(&self, x: f32, z: f32) -> Option<(f32, f32)> {
        if self.standable(x, z) {
            return Some((x, z));
        }
        (1..=30).find_map(|ring| {
            let r = ring as f32 * 10.0;
            (0..36)
                .map(|k| k as f32 * std::f32::consts::TAU / 36.0)
                .map(|a| (x + r * a.cos(), z + r * a.sin()))
                .find(|(px, pz)| self.standable(*px, *pz))
        })
    }
}
