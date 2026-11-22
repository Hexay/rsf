//! `PersistentTimer` / `PersistentTimerSet` (PersistentTimer.cs, PersistentTimerSet.cs) over
//! plain state: the owner's `Invoke(Fire)` / `CancelInvoke(Fire)` and the `onStarted` /
//! `onElapsed` delegates come back as [`TimerEffect`]s. Breadth pass: unwired.

/// What a timer asks of its owner, in call order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimerEffect {
    CancelInvoke { id: i32 },
    Invoke { id: i32, delay: f32 },
    OnStarted { id: i32 },
    OnElapsed { id: i32 },
    /// `Debug.LogError` of two timers claiming one id.
    DuplicateId { id: i32 },
}

/// One `PersistentTimer`; `time_left` is the `TimeUntil` stamp (`Time.time + duration`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PersistentTimer {
    pub id: i32,
    pub carry_on_replace: bool,
    pub running: bool,
    pub time_left: f32,
}

impl PersistentTimer {
    pub fn new(id: i32) -> Self {
        Self { id, carry_on_replace: true, running: false, time_left: 0.0 }
    }

    /// port: PersistentTimer.Start
    #[crate::probe::hit]
    pub fn start(&mut self, now: f32, duration: f32, out: &mut Vec<TimerEffect>) {
        out.push(TimerEffect::CancelInvoke { id: self.id });
        self.running = true;
        self.time_left = now + duration.max(0.0);
        out.push(TimerEffect::Invoke { id: self.id, delay: self.time_left - now });
        out.push(TimerEffect::OnStarted { id: self.id });
    }

    /// port: PersistentTimer.Stop
    #[crate::probe::hit]
    pub fn stop(&mut self, out: &mut Vec<TimerEffect>) {
        self.running = false;
        out.push(TimerEffect::CancelInvoke { id: self.id });
    }

    /// port: PersistentTimer.get_Remaining
    #[crate::probe::hit]
    pub fn remaining(&self, now: f32) -> f32 {
        if !self.running {
            return 0.0;
        }
        (self.time_left - now).max(0.0)
    }

    /// port: PersistentTimer.RemainingFrom — `timeLeft.LeftFrom(cachedTime)`.
    #[crate::probe::hit]
    pub fn remaining_from(&self, cached_time: f32) -> f32 {
        if !self.running {
            return 0.0;
        }
        (self.time_left - cached_time).max(0.0)
    }

    /// port: PersistentTimer.Fire
    #[crate::probe::hit]
    pub fn fire(&mut self, out: &mut Vec<TimerEffect>) {
        self.running = false;
        out.push(TimerEffect::OnElapsed { id: self.id });
    }
}

/// `PersistentTimerSet.timers`, registration order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PersistentTimerSet {
    pub timers: Vec<PersistentTimer>,
}

/// One `ProtoBuf.PersistentTimer`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SavedTimer {
    pub id: i32,
    pub remaining: f32,
}

impl PersistentTimerSet {
    /// port: PersistentTimerSet.Find — the first timer with `id`.
    #[crate::probe::hit]
    pub fn find(&self, id: i32) -> Option<usize> {
        self.timers.iter().position(|t| t.id == id)
    }

    /// port: PersistentTimerSet.Register — a duplicate id is logged and still added.
    #[crate::probe::hit]
    pub fn register(&mut self, timer: PersistentTimer, out: &mut Vec<TimerEffect>) {
        if self.find(timer.id).is_some() {
            out.push(TimerEffect::DuplicateId { id: timer.id });
        }
        self.timers.push(timer);
    }

    /// port: PersistentTimerSet.Save — the running timers, `RemainingFrom(cachedTime)`.
    #[crate::probe::hit]
    pub fn save(&self, into: &mut Vec<SavedTimer>, cached_time: f32) {
        for t in &self.timers {
            if t.running {
                into.push(SavedTimer { id: t.id, remaining: t.remaining_from(cached_time) });
            }
        }
    }

    /// port: PersistentTimerSet.Load — a saved timer with time left restarts, else elapses.
    #[crate::probe::hit]
    pub fn load(&mut self, saved: Option<&[SavedTimer]>, now: f32, out: &mut Vec<TimerEffect>) {
        let Some(saved) = saved else { return };
        for item in saved {
            let Some(i) = self.find(item.id) else { continue };
            if item.remaining > 0.0 {
                self.timers[i].start(now, item.remaining, out);
            } else {
                out.push(TimerEffect::OnElapsed { id: item.id });
            }
        }
    }

    /// port: PersistentTimerSet.CopyTo — carried timers restart (or stop) on `other`.
    #[crate::probe::hit]
    pub fn copy_to(&self, other: &mut PersistentTimerSet, now: f32, out: &mut Vec<TimerEffect>) {
        for t in &self.timers {
            if !t.carry_on_replace {
                continue;
            }
            let Some(i) = other.find(t.id) else { continue };
            if t.running {
                other.timers[i].start(now, t.remaining(now), out);
            } else {
                other.timers[i].stop(out);
            }
        }
    }
}
