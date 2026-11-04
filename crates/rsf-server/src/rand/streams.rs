//! Unpinned draws: one [`SimRng`] per site, seeded from the site's name. A draw added, removed
//! or reordered at one site moves only that site's later draws, never another's (the
//! shared-generator shift that made unrelated regress entries move by 1–3).

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use crate::sim::SimRng;

#[derive(Resource, Debug, Default, Clone)]
pub struct SimStreams(HashMap<String, SimRng>);

/// FNV-1a over the site name: stable across runs, builds and platforms (std's hasher is not).
fn seed(site: &str) -> u64 {
    site.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3))
}

impl SimStreams {
    /// `site`'s stream, created on its first draw.
    pub fn get(&mut self, site: &str) -> &mut SimRng {
        self.0.entry(site.to_owned()).or_insert_with(|| SimRng::seeded(seed(site)))
    }

    /// A copy of `site`'s stream as it stands (its first draws if it has none yet).
    pub fn peek(&self, site: &str) -> SimRng {
        self.0.get(site).cloned().unwrap_or_else(|| SimRng::seeded(seed(site)))
    }

    pub fn set(&mut self, site: &str, g: SimRng) {
        self.0.insert(site.to_owned(), g);
    }
}
