//! When a replayed sentry's `TargetScan` looks for a target (`authDirty`, `Sentry.scantimer`): in vanilla's
//! recorded frames, so the 1 s timer keeps vanilla's phase, and with the trigger's contents of its physics steps.

use super::scan::SCAN_TIMER;

/// Half the replay's 1 ms packet delay (`clocks::frames`).
const REACH: f32 = 0.0005;

/// `lastScanTime`, `authDirty` (since when) and how far both were looked at, in `Time.time`.
#[derive(Debug, Clone, Default)]
pub struct ScanClock {
    scanned: f32,
    dirty: Option<f32>,
    step: Option<f32>,
    /// The physics step that found someone in the empty trigger.
    occupied: Option<f32>,
    /// The previous look and this one, both the last frame begun by then.
    from: Option<f32>,
    last: f32,
}

impl ScanClock {
    /// A sentry spawned after the physics step at `step`: its trigger is empty until the next.
    pub fn spawned(step: f32) -> Self {
        Self { step: Some(step), ..Default::default() }
    }

    /// Whether `step` is a physics step the trigger has not met yet (`OnTriggerEnter`).
    pub fn new_step(&mut self, step: f32) -> bool {
        self.step.replace(step) != Some(step)
    }

    /// Once per step of ours, before the scan; `frames`: vanilla's recorded `frame_tts`, empty without them.
    pub fn look(&mut self, frames: &[u32], now: f32) {
        let begun = frames.partition_point(|&t| f32::from_bits(t) <= now + REACH);
        let within = begun.checked_sub(1).filter(|_| begun < frames.len());
        let last = within.and_then(|k| frames.get(k)).map_or(now, |&t| f32::from_bits(t));
        self.from = (self.last > 0.0).then_some(self.last);
        self.last = last;
    }

    /// `authDirty = true` at `at`; `None`: in the frame looked at.
    pub fn set_dirty(&mut self, at: Option<f32>) {
        self.dirty = Some(at.unwrap_or(self.last));
    }

    /// The frame that scans, if one begun by now does; `occupied`: the trigger holds someone.
    pub fn scan(&mut self, frames: &[u32], occupied: bool) -> Option<f32> {
        let first = |due: f32| match frames.get(frames.partition_point(|&t| f32::from_bits(t) < due)) {
            Some(&t) => Some(f32::from_bits(t)).filter(|&t| t <= self.last),
            None => (due <= self.last).then_some(self.last),
        };
        self.occupied = occupied.then(|| self.occupied.or(self.step).unwrap_or(self.last));
        // the frames up to `from` had their look at the timer
        let from = self.from.map_or(f32::NEG_INFINITY, f32::next_up);
        let timed = self.occupied.and_then(|o| first((self.scanned + SCAN_TIMER).max(from).max(o)));
        let at = self.dirty.and_then(first).into_iter().chain(timed).min_by(f32::total_cmp)?;
        self.dirty = None;
        self.scanned = at;
        Some(at)
    }
}
