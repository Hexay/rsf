//! How long the live loop's frames take: a line a minute with `RUST_LOG=frame_times=debug`.

use std::time::Duration;

const REPORT_EVERY: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct FrameTimes {
    took: Vec<Duration>,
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
        if let Some(s) = self.add(now, took) {
            tracing::debug!(target: "frame_times", "{} frames, median {:?}, p99 {:?}, max {:?}", s.frames, s.median, s.p99, s.max);
        }
    }
}
