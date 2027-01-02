//! Unpinned draws: one [`SimRng`] per site, seeded from the site's name. A draw added, removed
//! or reordered at one site moves only that site's later draws, never another's (the
//! shared-generator shift that made unrelated regress entries move by 1–3).

use bevy_ecs::prelude::*;
use rustc_hash::FxHashMap;

use crate::sim::SimRng;

/// `.1`: the world's stand-in while its draws are lent (`rand::lend::lend_detached`); a draw panics.
#[derive(Resource, Debug, Default, Clone)]
pub struct SimStreams(FxHashMap<String, SimRng>, bool);

/// FNV-1a over the site name: stable across runs, builds and platforms (std's hasher is not).
fn seed(site: &str) -> u64 {
    site.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3))
}

impl SimStreams {
    /// `site`'s stream, created on its first draw.
    pub fn get(&mut self, site: &str) -> &mut SimRng {
        self.check(site);
        if !self.0.contains_key(site) {
            self.0.insert(site.to_owned(), SimRng::seeded(seed(site)));
        }
        self.0.get_mut(site).unwrap_or_else(|| unreachable!("inserted above"))
    }

    /// A copy of `site`'s stream as it stands (its first draws if it has none yet).
    pub fn peek(&self, site: &str) -> SimRng {
        self.check(site);
        self.0.get(site).cloned().unwrap_or_else(|| SimRng::seeded(seed(site)))
    }

    pub fn set(&mut self, site: &str, g: SimRng) {
        self.check(site);
        self.0.insert(site.to_owned(), g);
    }

    /// Whether this is the world's stand-in while its draws are lent (draws from it panic).
    pub fn is_lent(&self) -> bool {
        self.1
    }

    pub(super) fn set_lent(&mut self, on: bool) {
        self.1 = on;
    }

    fn check(&self, site: &str) {
        if self.1 {
            panic!("rand: draw at site `{site}` on the world while its draws are lent (rand::lend::lend_detached)");
        }
    }
}
