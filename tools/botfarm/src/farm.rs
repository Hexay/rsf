//! What the lanes of one run share: the run config, the surface, the cumulative coverage, the
//! scenario and vanilla counters, and the replay slots that bound the pipeline.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex};

use crate::config::Config;
use crate::coverage::Coverage;
use crate::report;
use crate::scenario::Record;
use crate::surface::Surface;

/// Replays in flight at once (each is one CPU-bound process); a lane waits for a slot before
/// it starts its next scenario.
pub const REPLAY_SLOTS: usize = 2;

pub struct Farm<'a> {
    pub cfg: &'a Config,
    pub surface: &'a Surface,
    pub coverage: Mutex<Coverage>,
    pub coverage_path: PathBuf,
    next_n: AtomicU32,
    next_k: AtomicU32,
    busy: Mutex<usize>,
    freed: Condvar,
    /// Serializes report writes (they also rewrite causes.json) and rally computations.
    pub report: Mutex<()>,
    pub rallies: Mutex<()>,
}

/// A held replay slot, given back on drop.
pub struct Slot<'a>(&'a Farm<'a>);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.busy.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        self.0.freed.notify_one();
    }
}

impl<'a> Farm<'a> {
    pub fn new(cfg: &'a Config, surface: &'a Surface, coverage: Coverage, coverage_path: PathBuf) -> Self {
        Self {
            cfg,
            surface,
            coverage: Mutex::new(coverage),
            coverage_path,
            next_n: AtomicU32::new(1),
            next_k: AtomicU32::new(1),
            busy: Mutex::new(0),
            freed: Condvar::new(),
            report: Mutex::new(()),
            rallies: Mutex::new(()),
        }
    }

    /// The next scenario number, or `None` once the stop file is there or `--max-scenarios` ran.
    pub fn take_scenario(&self) -> Option<u32> {
        if self.cfg.stop_file.exists() {
            return None;
        }
        let n = self.next_n.fetch_add(1, Ordering::SeqCst);
        (!self.cfg.max_scenarios.is_some_and(|m| n > m)).then_some(n)
    }

    /// The next `vanilla-<k>` number of the run.
    pub fn take_vanilla(&self) -> u32 {
        self.next_k.fetch_add(1, Ordering::SeqCst)
    }

    /// Blocks until fewer than [`REPLAY_SLOTS`] replays run.
    pub fn replay_slot(&'a self) -> Slot<'a> {
        let mut busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        while *busy >= REPLAY_SLOTS {
            busy = self.freed.wait(busy).unwrap_or_else(|e| e.into_inner());
        }
        *busy += 1;
        Slot(self)
    }

    /// Runs `f` on the coverage and saves it.
    pub fn with_coverage<T>(&self, f: impl FnOnce(&mut Coverage) -> T) -> T {
        let mut c = self.coverage.lock().unwrap_or_else(|e| e.into_inner());
        let r = f(&mut c);
        if let Err(e) = c.save(&self.coverage_path) {
            eprintln!("botfarm: {e}");
        }
        r
    }

    /// Prints a landed scenario's line and rewrites the report.
    pub fn announce(&self, r: &Record) {
        let (acts, diff) = r.replay.as_ref().map_or((0, 0), |x| {
            (x.connections.iter().map(|c| c.actions).sum::<usize>(), x.connections.iter().map(|c| c.differ).sum::<usize>())
        });
        let err = r.error.as_deref().map(|e| format!(" ({e})")).unwrap_or_default();
        println!(
            "s{} {} (vanilla-{}): {} — {} coverage lines, {} new entries, {diff}/{acts} actions differ{err}",
            r.n,
            r.scenario,
            r.vanilla,
            r.status,
            r.coverage_lines,
            r.new_keys.len()
        );
        let _g = self.report.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = report::write(&self.cfg.run_dir(), &self.cfg.root, self.surface) {
            eprintln!("botfarm: report: {e}");
        }
    }
}
