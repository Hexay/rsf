//! What each part of the live scene's fixed step costs: a line a minute with `RUST_LOG=physx_times=debug`.

use std::time::{Duration, Instant};

const REPORT_EVERY: usize = 960;

/// A running step's parts so far; `None`: nobody listens.
pub(super) struct Laps(Option<(Instant, Vec<(&'static str, Duration)>)>);

impl Laps {
    pub(super) fn start() -> Laps {
        Laps(tracing::enabled!(target: "physx_times", tracing::Level::DEBUG).then(|| (Instant::now(), Vec::new())))
    }

    /// `part` ends here.
    pub(super) fn lap(&mut self, part: &'static str) {
        if let Some((since, parts)) = &mut self.0 {
            let now = Instant::now();
            parts.push((part, now - *since));
            *since = now;
        }
    }
}

#[derive(Default)]
pub(super) struct StepTimes {
    totals: Vec<Duration>,
    parts: Vec<(&'static str, Duration)>,
}

impl StepTimes {
    /// `load`: `rsf_physx::World::load`'s after the step.
    pub(super) fn log(&mut self, laps: Laps, load: [u32; 3]) {
        let Some((_, step)) = laps.0 else { return };
        if tracing::enabled!(target: "slow_frames", tracing::Level::DEBUG) {
            let parts: Vec<String> = step.iter().map(|(n, t)| format!("{n} {:.2}", t.as_secs_f64() * 1e3)).collect();
            let [awake, pairs, touching] = load;
            crate::sim::frame_times::note_step(format!("awake {awake}, pairs {pairs}, touching {touching}, {}", parts.join(", ")));
        }
        self.totals.push(step.iter().map(|p| p.1).sum());
        for (name, took) in step {
            match self.parts.iter_mut().find(|p| p.0 == name) {
                Some(p) => p.1 += took,
                None => self.parts.push((name, took)),
            }
        }
        if self.totals.len() < REPORT_EVERY {
            return;
        }
        let StepTimes { mut totals, parts } = std::mem::take(self);
        totals.sort_unstable();
        let last = totals.len() - 1;
        let steps = totals.len() as f64;
        let parts: Vec<String> = parts.iter().map(|(n, t)| format!("{n} {:.3}", t.as_secs_f64() * 1e3 / steps)).collect();
        tracing::debug!(target: "physx_times", "{} steps, median {:?}, p99 {:?}, max {:?}; mean ms: {}", totals.len(), totals[last / 2], totals[last * 99 / 100], totals[last], parts.join(", "));
    }
}
