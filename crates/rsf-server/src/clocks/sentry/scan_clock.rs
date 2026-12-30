//! When a replayed sentry's `TargetScan` looks for a target (`authDirty`, `Sentry.scantimer`): in vanilla's
//! recorded frames, so the 1 s timer keeps vanilla's phase, and with the trigger's contents of its physics steps.

use bevy_ecs::prelude::World;

use super::scan::SCAN_TIMER;

/// Half the replay's 1 ms packet delay (`clocks::frames`).
const REACH: f32 = 0.0005;

/// Vanilla's recorded clocks, for as long as `clocks::frame` has them out of `SpawnPins`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Recorded<'a> {
    /// `frame_tts`, empty without them.
    pub frames: &'a [u32],
    /// `rt_steps`.
    pub skews: &'a [(u32, f32)],
    /// `RealTimeSkew`, before the first of `skews`.
    pub skew: f32,
}

impl<'a> Recorded<'a> {
    pub fn of(world: &World, frames: &'a [u32], skews: &'a [(u32, f32)]) -> Self {
        Self { frames, skews, skew: world.get_resource::<crate::sim::RealTimeSkew>().map_or(0.0, |s| s.0) }
    }

    /// `realtimeSinceStartupAsDouble` in the frame at `time`.
    pub fn real(&self, time: f32) -> f64 {
        f64::from(time) + f64::from(crate::sim::skew_at(self.skews, self.skew, time))
    }

    /// The first frame from `from` on that has begun by `last` and passes `due`; past the recorded frames, ours at `last`.
    fn first(&self, from: f32, last: f32, due: impl Fn(f32) -> bool) -> Option<f32> {
        let k = self.frames.partition_point(|&t| f32::from_bits(t) < from);
        if k == self.frames.len() {
            return Some(last).filter(|&t| from <= t && due(t));
        }
        self.frames[k..].iter().map(|&t| f32::from_bits(t)).take_while(|&t| t <= last).find(|&t| due(t))
    }
}

/// `authDirty` (since when) and how far it was looked at in `Time.time`, `lastScanTime` in real time.
#[derive(Debug, Clone, Default)]
pub struct ScanClock {
    scanned: f64,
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

    /// Once per step of ours, before the scan.
    pub fn look(&mut self, rec: Recorded, now: f32) {
        let begun = rec.frames.partition_point(|&t| f32::from_bits(t) <= now + REACH);
        let within = begun.checked_sub(1).filter(|_| begun < rec.frames.len());
        let last = within.and_then(|k| rec.frames.get(k)).map_or(now, |&t| f32::from_bits(t));
        self.from = (self.last > 0.0).then_some(self.last);
        self.last = last;
    }

    /// `authDirty = true` at `at`; `None`: in the frame looked at.
    pub fn set_dirty(&mut self, at: Option<f32>) {
        self.dirty = Some(at.unwrap_or(self.last));
    }

    /// `lastScanTime` and `authDirty` (since `at`) as a mark found them.
    pub fn restore(&mut self, scanned: f64, at: Option<f32>) {
        self.scanned = scanned;
        self.dirty = at;
    }

    /// From `at` on the trigger holds someone, or nobody.
    pub fn occupy(&mut self, at: f32, occupied: bool) {
        self.occupied = occupied.then(|| self.occupied.unwrap_or(at));
    }

    /// The frame that scans, if one begun by now does; `occupied`: the trigger holds someone.
    pub fn scan(&mut self, rec: Recorded, occupied: bool) -> Option<f32> {
        self.occupied = occupied.then(|| self.occupied.or(self.step).unwrap_or(self.last));
        // the frames up to `from` had their look at the timer
        let from = self.from.map_or(f32::NEG_INFINITY, f32::next_up);
        let due = |t: f32| rec.real(t) - self.scanned >= f64::from(SCAN_TIMER);
        let timed = self.occupied.and_then(|o| rec.first(from.max(o), self.last, due));
        let dirty = self.dirty.and_then(|d| rec.first(d, self.last, |_| true));
        let at = dirty.into_iter().chain(timed).min_by(f32::total_cmp)?;
        self.dirty = None;
        self.scanned = rec.real(at);
        Some(at)
    }
}
