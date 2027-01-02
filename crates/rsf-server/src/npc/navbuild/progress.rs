//! How far the bake is and what it costs the sim thread: a line every 10 s at debug, one at info when it is done.

use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(10);

pub(super) struct Progress {
    began: Instant,
    told: Instant,
    done: bool,
    wanted: usize,
    added: usize,
    ticks: u32,
    /// The sim thread's landing and listing since the last line, and the longest of a tick at all.
    spent: [Duration; 2],
    worst: [Duration; 2],
}

fn ms(d: [Duration; 2]) -> [f64; 2] {
    d.map(|d| d.as_secs_f64() * 1e3)
}

impl Progress {
    pub fn new(wanted: usize) -> Self {
        let now = Instant::now();
        Self { began: now, told: now, done: false, wanted, added: 0, ticks: 0, spent: Default::default(), worst: Default::default() }
    }

    pub fn tick(&mut self, took: [Duration; 2], added: usize) {
        self.added += added;
        self.ticks += 1;
        for ((spent, worst), d) in self.spent.iter_mut().zip(&mut self.worst).zip(took) {
            *spent += d;
            *worst = d.max(*worst);
        }
    }

    /// `out`, `landed`: tiles handed out and landed; `parked`: built ones waiting for those before them.
    pub fn report(&mut self, out: u64, landed: u64, parked: usize, built: bool) {
        let s = self.began.elapsed().as_secs_f64();
        if built && !self.done {
            self.done = true;
            let [land, list] = ms(self.worst);
            let what = if self.wanted > 0 { "the map's navmesh is built" } else { "the tiles asked for at the start are built" };
            tracing::info!("navbuild: {what}: {} tiles in {s:.1} s, worst tick {land:.2} ms landing, {list:.2} ms listing", self.added);
        }
        if self.done || self.told.elapsed() < EVERY {
            return;
        }
        let [land, list] = ms(std::mem::take(&mut self.spent));
        tracing::debug!(
            "navbuild: {s:.0} s: {out} of {} tiles handed out, {landed} landed, {parked} waiting to; last {} ticks {land:.0} ms landing, {list:.0} ms listing",
            self.wanted,
            self.ticks
        );
        (self.told, self.ticks) = (Instant::now(), 0);
    }
}
