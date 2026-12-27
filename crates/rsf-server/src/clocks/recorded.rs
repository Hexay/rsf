//! Which of the capture's clock hooks recorded anything (older captures lack some).

use super::pins::{ClockPins, Tick};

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
    pub fn inventory_run_after(&self, user: u64, now: f32) -> Option<Option<&Tick>> {
        let runs = self.inventory.get(&user.to_string())?;
        Some(runs.get(runs.partition_point(|t| t.at() <= now)))
    }

    /// When ours takes a recorded run, in sim seconds (`shift` = sim clock − vanilla's `Time.time`), delayed as
    /// the packets are: when vanilla ran it, after all its frame's packets. On the frame `grid`, whose steps
    /// are the frames' starts, at its frame's or with the last packet read before it.
    pub fn run_due(&self, run: &Tick, shift: f64, grid: bool) -> f32 {
        let since = if grid { run.after } else { run.ran.or(run.after) };
        let since = since.zip(self.frame_origin).map_or(f64::NEG_INFINITY, |(t, origin)| t + origin);
        (f64::from(run.at()).max(since) + self.frame_lag + shift) as f32
    }
}
