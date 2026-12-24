//! Which of the capture's clock hooks recorded anything (older captures lack some).

use super::pins::ClockPins;

impl ClockPins {
    /// HerdTap's records exist: they also pin the loaded overgrazed areas' expiry. Every window
    /// has herd state entries (a herd changes state within seconds).
    pub fn herd_recorded(&mut self) -> bool {
        *self.herd_recorded.get_or_insert(!self.herd_state.is_empty() || !self.herd_flag.is_empty())
    }

    /// Credits recorded: an older capture's forgetting without them would undo vanilla's credits.
    pub fn familiar_recorded(&mut self) -> bool {
        *self.familiar_recorded.get_or_insert(!self.herd_familiar.is_empty())
    }

    /// The spoil queue's jobs are recorded: ours runs them, not its own (`spoil_queue`).
    pub fn spoil_recorded(&mut self) -> bool {
        *self.spoil_recorded.get_or_insert(self.recorded && !self.spoil.is_empty())
    }

    /// The livestock needs queue's jobs are recorded: ours runs them, not its own (`needs`).
    pub fn needs_recorded(&mut self) -> bool {
        *self.needs_recorded.get_or_insert(self.recorded && !self.needs.is_empty())
    }

    /// `user`'s first recorded `InventoryUpdate` run after `now` (vanilla's game clock): `None`
    /// when the capture has none of theirs, `Some(None)` past their last.
    pub fn inventory_run_after(&self, user: u64, now: f32) -> Option<Option<f32>> {
        let runs = self.inventory.get(&user.to_string())?;
        let at = |t: &super::pins::Tick| t.tt.map_or(f32::NEG_INFINITY, f32::from_bits);
        Some(runs.get(runs.partition_point(|t| at(t) <= now)).map(at))
    }
}
