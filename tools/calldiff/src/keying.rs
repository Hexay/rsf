//! What frame a side's frame pairs on. Keys are `f32`s, ascending through each file; `--shift`
//! is in key units. [`TimeKeys`] (the default) keys on vanilla's `Time.time`; a det mode keys on
//! frame indices instead (its boot clock is frozen, so times collapse the boot onto one frame).

use std::collections::BTreeMap;

use super::load::fold_key;

pub trait Keying {
    /// Vanilla's frame `frame` whose latest record has `Time.time` bits `tt`; `None` drops it.
    fn vanilla(&self, frame: u64, tt: u32) -> Option<f32>;
    /// Keys vanilla has besides its frames' (frames without records).
    fn extra(&self) -> Vec<f32> {
        Vec::new()
    }
    /// Ours' frame (step) `frame` stamped `vt`; `vkeys`: vanilla's keys, sorted. `None` drops it.
    fn ours(&self, vkeys: &[f32], frame: u64, vt: u32) -> Option<f32>;
}

/// Vanilla's frame start `Time.time` ([`super::load::starts`], else its latest record's `tt`);
/// ours' steps fold onto the latest vanilla frame begun by their `vt`.
pub struct TimeKeys<'a> {
    pub starts: &'a BTreeMap<u64, f32>,
}

impl Keying for TimeKeys<'_> {
    fn vanilla(&self, frame: u64, tt: u32) -> Option<f32> {
        Some(self.starts.get(&frame).copied().unwrap_or(f32::from_bits(tt)))
    }

    fn extra(&self) -> Vec<f32> {
        self.starts.values().copied().collect()
    }

    fn ours(&self, vkeys: &[f32], _frame: u64, vt: u32) -> Option<f32> {
        fold_key(vkeys, f32::from_bits(vt))
    }
}
