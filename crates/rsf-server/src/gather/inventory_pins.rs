//! `BasePlayer.InventoryUpdate` pins (tools/replay ticks.rs): when vanilla's invoke ran, and its
//! repeat (`0.1 × Random.Range(0.99, 1.01)`, drawn per wake) fitted from those runs.

use std::collections::HashMap;

use serde::Deserialize;

/// How long after a wake its first observed run may come and still be that wake's.
const WAKE_REACH: f64 = 5.0;

// Gotcha: string keys — SpawnPins' file flattens this, and u64 keys then fail to parse.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct InventoryPins {
    /// Runs, pin-clock seconds (one replayed player).
    #[serde(default)]
    inventory_ticks: Vec<f64>,
    /// The same per userid, when several replayed players are pinned.
    #[serde(default)]
    inventory_ticks_by_user: HashMap<String, Vec<f64>>,
    /// Per wake: its first observed run and the fitted repeat.
    #[serde(default)]
    inventory_periods: Vec<[f64; 2]>,
    #[serde(default)]
    inventory_periods_by_user: HashMap<String, Vec<[f64; 2]>>,
}

impl InventoryPins {
    /// The runs pinned for `userid`.
    pub fn ticks_of(&self, userid: u64) -> &[f64] {
        self.inventory_ticks_by_user.get(&userid.to_string()).unwrap_or(&self.inventory_ticks)
    }

    /// The repeat fitted for `userid`'s wake at `at` (pin-clock seconds): its first run's.
    pub fn period_of(&self, userid: u64, at: f64) -> Option<f32> {
        let wakes = self.inventory_periods_by_user.get(&userid.to_string()).unwrap_or(&self.inventory_periods);
        wakes
            .iter()
            .filter(|w| w[0] >= at && w[0] - at <= WAKE_REACH)
            .min_by(|a, b| a[0].total_cmp(&b[0]))
            .map(|w| w[1] as f32)
    }
}
