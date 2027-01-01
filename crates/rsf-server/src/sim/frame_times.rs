//! How long the live loop's frames take: a line a minute with `RUST_LOG=frame_times=debug`; with
//! `slow_frames=debug,physx_times=debug` a line for each over [`SLOW`], with its PhysX steps.

use std::cell::{Cell, RefCell};
use std::time::Duration;

const REPORT_EVERY: Duration = Duration::from_secs(60);
const SLOW: Duration = Duration::from_millis(4);

thread_local! {
    static STEPS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static FIXED_STEPS: Cell<u32> = const { Cell::new(0) };
}

/// A physics step of the running frame, PhysX or not.
pub fn note_fixed_step() {
    FIXED_STEPS.set(FIXED_STEPS.get() + 1);
}

/// A PhysX step of the running frame, for its line if it turns out slow.
pub fn note_step(step: String) {
    STEPS.with_borrow_mut(|s| s.push(step));
}

#[derive(Default)]
pub struct FrameTimes {
    took: Vec<Duration>,
    /// Those with a physics step.
    stepped: Vec<Duration>,
    since: Duration,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    pub frames: usize,
    pub median: Duration,
    pub p99: Duration,
    pub max: Duration,
}

impl FrameTimes {
    /// A frame that ended at `now` after `took`; the summary of the last minute's when one is due.
    pub fn add(&mut self, now: Duration, took: Duration) -> Option<Summary> {
        self.took.push(took);
        if now.saturating_sub(self.since) < REPORT_EVERY {
            return None;
        }
        self.since = now;
        let mut took = std::mem::take(&mut self.took);
        took.sort_unstable();
        let last = took.len() - 1;
        Some(Summary { frames: took.len(), median: took[last / 2], p99: took[last * 99 / 100], max: took[last] })
    }

    pub fn log(&mut self, now: Duration, took: Duration) {
        let steps = STEPS.take();
        if took > SLOW {
            tracing::debug!(target: "slow_frames", "{took:.1?}, {} steps {}", steps.len(), steps.join(" | "));
        }
        if FIXED_STEPS.take() > 0 {
            self.stepped.push(took);
        }
        if let Some(s) = self.add(now, took) {
            let mut stepped = std::mem::take(&mut self.stepped);
            stepped.sort_unstable();
            let at = |percent: usize| stepped.get(stepped.len().saturating_sub(1) * percent / 100).copied().unwrap_or_default();
            let (n, median, high) = (stepped.len(), at(50), at(90));
            tracing::debug!(target: "frame_times", "{} frames, median {:?}, p99 {:?}, max {:?}; with a fixed step {n}, median {median:?}, p90 {high:?}", s.frames, s.median, s.p99, s.max);
        }
    }
}
