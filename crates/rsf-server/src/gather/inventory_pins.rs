//! `BasePlayer.InventoryUpdate` pins (tools/replay ticks.rs): when vanilla's invoke ran. The
//! per-wake repeat fitted from them (`inventory_periods`) is not used: batch 19 measured it worse
//! (bagpose-savedlaunch-s6, inv5-weaponmod-s30, hang-spread-s29, held-loot-s39).

use std::collections::HashMap;

use serde::Deserialize;

// Gotcha: string keys — SpawnPins' file flattens this, and u64 keys then fail to parse.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct InventoryPins {
    /// Runs, pin-clock seconds (one replayed player).
    #[serde(default)]
    inventory_ticks: Vec<f64>,
    /// The same per userid, when several replayed players are pinned.
    #[serde(default)]
    inventory_ticks_by_user: HashMap<String, Vec<f64>>,
    /// Per run of `inventory_ticks_by_user`, its frame's `Time.time` (f32 bits; replay `inventory_runs::send_frames`).
    #[serde(default)]
    inventory_frames_by_user: HashMap<String, Vec<Option<u32>>>,
}

impl InventoryPins {
    /// The runs pinned for `userid`.
    pub fn ticks_of(&self, userid: u64) -> &[f64] {
        self.inventory_ticks_by_user.get(&userid.to_string()).unwrap_or(&self.inventory_ticks)
    }

    /// The frame of run `i` of [`Self::ticks_of`].
    pub fn frame_of(&self, userid: u64, i: usize) -> Option<f32> {
        self.inventory_frames_by_user.get(&userid.to_string())?.get(i).copied().flatten().map(f32::from_bits)
    }
}
