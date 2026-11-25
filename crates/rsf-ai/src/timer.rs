//! Facepunch's `TimeSince` / `TimeUntil` (stamps on `Time.time`) and `PersistentTimer`'s reads.
//! `TimeSince = v` stores `Time.time - v`, reads `Time.time - stamp`; `TimeUntil = v` stores
//! `Time.time + v`, reads `stamp - Time.time`. A default field is a stamp of 0 (game start).

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TimeSince(pub f32);

impl TimeSince {
    pub fn set(&mut self, now: f32, v: f32) {
        self.0 = now - v;
    }

    pub fn get(self, now: f32) -> f32 {
        now - self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TimeUntil(pub f32);

impl TimeUntil {
    pub fn set(&mut self, now: f32, v: f32) {
        self.0 = now + v;
    }

    pub fn get(self, now: f32) -> f32 {
        self.0 - now
    }
}

/// `PersistentTimer`: `Start`/`Stop` (the owner's `Invoke(Fire)`) stay the host's.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PersistentTimer {
    pub running: bool,
    pub time_left: TimeUntil,
}

impl PersistentTimer {
    /// port: PersistentTimer.get_Remaining
    pub fn remaining(&self, now: f32) -> f32 {
        if !self.running {
            return 0.0;
        }
        self.time_left.get(now).max(0.0)
    }

    /// port: PersistentTimer.get_IsRunning
    pub fn is_running(&self) -> bool {
        self.running
    }
}
