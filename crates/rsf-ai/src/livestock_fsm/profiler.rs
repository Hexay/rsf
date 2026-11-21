//! `LivestockProfiler`: per-section wall-clock totals for the needs queue and the FSM tick.
//! Vanilla's statics are one [`Profiler`]; `Stopwatch` ticks are the caller's clock.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Needs,
    Fsm,
}

const COUNT: usize = 2;

/// `LivestockProfiler.Scope`: `started` = `Stopwatch.GetTimestamp()` when enabled, else 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub section: Section,
    pub started: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profiler {
    pub enabled: bool,
    pub elapsed: [i64; COUNT],
    pub calls: [i32; COUNT],
    pub first_frame: i32,
    pub last_frame: i32,
    /// `Stopwatch.Frequency`.
    pub frequency: i64,
}

impl Default for Profiler {
    fn default() -> Self {
        Self { enabled: false, elapsed: [0; COUNT], calls: [0; COUNT], first_frame: -1, last_frame: -1, frequency: 1 }
    }
}

impl Profiler {
    /// port: Rust.Ai.Gen2.LivestockProfiler.Sample
    /// (with the `Scope` constructor.)
    pub fn sample(&self, section: Section, timestamp: i64) -> Scope {
        Scope { section, started: if self.enabled { timestamp } else { 0 } }
    }

    /// port: Rust.Ai.Gen2.LivestockProfiler+Scope.Dispose
    pub fn dispose(&mut self, scope: Scope, timestamp: i64, frame: i32) {
        if self.enabled {
            self.record(scope.section, timestamp - scope.started, frame);
        }
    }

    /// port: Rust.Ai.Gen2.LivestockProfiler.Record
    /// `frame` = `Time.frameCount`.
    pub fn record(&mut self, section: Section, ticks: i64, frame: i32) {
        self.elapsed[section as usize] += ticks;
        self.calls[section as usize] += 1;
        if self.first_frame < 0 {
            self.first_frame = frame;
        }
        self.last_frame = frame;
    }

    /// port: Rust.Ai.Gen2.LivestockProfiler.Reset
    pub fn reset(&mut self) {
        self.elapsed = [0; COUNT];
        self.calls = [0; COUNT];
        self.first_frame = -1;
        self.last_frame = -1;
    }

    /// port: Rust.Ai.Gen2.LivestockProfiler.get_FramesMeasured
    pub fn frames_measured(&self) -> i32 {
        if self.first_frame >= 0 { self.last_frame - self.first_frame + 1 } else { 0 }
    }

    /// port: Rust.Ai.Gen2.LivestockProfiler.TotalMicroseconds
    pub fn total_microseconds(&self, section: Section) -> f64 {
        self.elapsed[section as usize] as f64 * 1000000.0 / self.frequency as f64
    }

    /// port: Rust.Ai.Gen2.LivestockProfiler.MicrosecondsPerFrame
    pub fn microseconds_per_frame(&self, section: Section) -> f64 {
        let n = self.frames_measured();
        if n <= 0 { 0.0 } else { self.total_microseconds(section) / f64::from(n) }
    }

    /// port: Rust.Ai.Gen2.LivestockProfiler.MicrosecondsPerCall
    pub fn microseconds_per_call(&self, section: Section) -> f64 {
        let n = self.calls[section as usize];
        if n <= 0 { 0.0 } else { self.total_microseconds(section) / f64::from(n) }
    }

    /// port: Rust.Ai.Gen2.LivestockProfiler.CallsMeasured
    pub fn calls_measured(&self, section: Section) -> i32 {
        self.calls[section as usize]
    }
}
