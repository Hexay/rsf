//! `NPCEncounterTimer`: how long an NPC keeps a fight before it gives up (the FSM's
//! `EncounterEnd`). Ticks every work-queue run, ungated by the FSM's refresh interval.

#[derive(Debug, Clone, PartialEq)]
pub struct Encounter {
    pub give_up_duration: f32,
    pub remaining: Option<f32>,
    pub last_tick: Option<f64>,
}

impl Default for Encounter {
    fn default() -> Self {
        Self { give_up_duration: 120.0, remaining: None, last_tick: None }
    }
}

/// What a tick asks the host to do for the NPC's initial allies (and itself).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EncounterTick {
    /// Attacked < 5 s ago: every initial ally's timer restarts (`StartTimer`).
    pub restart_allies: bool,
    /// Ran out: this NPC gave up (fire `onShouldGiveUp`), then every ally's `GiveUp`.
    pub gave_up: bool,
}

/// `fireTimeMultiplier` / `mountedTimeMultiplier`.
pub const FIRE_RATE: f32 = 4.0;
pub const MOUNTED_RATE: f32 = 12.0;

impl Encounter {
    /// port: Rust.Ai.Gen2.NPCEncounterTimer.Tick
    /// `rate` = 12 for a mounted player target, else 4 near fire, else 1 (read only when counting).
    pub fn tick(&mut self, now: f64, has_target: bool, since_attacked: f32, rate: impl FnOnce() -> f32) -> EncounterTick {
        let last = *self.last_tick.get_or_insert(now);
        let dt = (now - last) as f32;
        self.last_tick = Some(now);
        let mut out = EncounterTick::default();
        match self.remaining {
            Some(_) if !has_target => self.remaining = None,
            None if has_target => self.start(),
            None => {}
            Some(_) => {
                if since_attacked < 5.0 {
                    self.start();
                    out.restart_allies = true;
                }
                let r = self.remaining.unwrap_or_default() - dt * rate();
                self.remaining = Some(r);
                if r <= 0.0 {
                    out.gave_up = self.give_up();
                }
            }
        }
        out
    }

    /// `StartTimer`.
    pub fn start(&mut self) {
        self.remaining = Some(self.give_up_duration);
    }

    /// `GiveUp`: true when it fired `onShouldGiveUp`.
    pub fn give_up(&mut self) -> bool {
        self.remaining.take().is_some()
    }
}
