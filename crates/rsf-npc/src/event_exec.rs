//! The `BaseAIEvent.Execute` dispatch and the overrides that read only the owner, its senses
//! and the state status.

use crate::event::{Event, EventKind, Status};
use crate::host::Host;
use crate::memory::Memory;

impl Event {
    /// port: BaseAIEvent.Execute
    /// Every subclass's override; `owner` = `Owner`, `aggro` = `senses.TimeInAgressiveState`.
    pub fn execute(&mut self, h: &mut dyn Host, m: &mut Memory, owner: u64, aggro: f32, status: Status) {
        use EventKind::*;
        let inv = self.inverted;
        match self.kind {
            Timer => self.timer(),
            And => self.result = false,
            StateError => self.state_error(status),
            StateFinished => self.state_finished(status),
            Chance => {
                self.result = inv;
                let flag = h.range("ChanceAIEvent.Execute", 0.0, 1.0) <= self.value;
                self.set(flag);
            }
            AggressionTimer => self.result = if inv { aggro < self.value } else { aggro >= self.value },
            TimeSinceThreat => {
                let t = h.time_since_threat();
                self.result = if inv { t < self.value } else { t >= self.value };
            }
            IsBlinded => {
                let b = h.blinded();
                self.set(b);
            }
            OnPositionMemorySet => {
                let fresh = m.position.time_since_set(5, h.realtime()) <= 0.5;
                self.result = fresh != inv;
            }
            PlayerDetected | ThreatDetected | TargetDetected | BestTargetDetected => self.detect(h, m),
            AmmoBelow => self.ammo_below(h),
            HungerAbove => match h.hunger_above(self.value) {
                Some(f) => self.set(f),
                None => self.result = false,
            },
            TirednessAbove => {
                self.result = inv;
                if let Some(f) = h.tiredness_above(self.value) {
                    self.set(f);
                }
            }
            _ => self.execute_on_input(h, m, owner),
        }
    }

    /// port: TimerAIEvent.Execute
    fn timer(&mut self) {
        self.result = self.inverted;
        self.elapsed += self.delta_time;
        if self.elapsed >= self.current_duration {
            self.result = !self.inverted;
        }
    }

    /// port: StateErrorAIEvent.Execute
    fn state_error(&mut self, status: Status) {
        self.result = if status == Status::Error { !self.inverted } else { self.inverted };
    }

    /// port: StateFinishedAIEvent.Execute
    fn state_finished(&mut self, status: Status) {
        self.result = if status == Status::Finished { !self.inverted } else { self.inverted };
    }

    /// port: AmmoBelowAIEvent.Execute
    fn ammo_below(&mut self, h: &mut dyn Host) {
        self.result = self.inverted;
        if let Some(f) = h.ammo_fraction() {
            self.set(f < self.value);
        }
    }

    /// port: TargetDetectedAIEvent.Execute
    /// port: BestTargetDetectedAIEvent.Execute
    /// The `GetNearest*` / `GetBestTarget` family: output slot set on a hit, cleared when inverted.
    fn detect(&mut self, h: &mut dyn Host, m: &mut Memory) {
        let inv = self.inverted;
        self.result = if self.kind == EventKind::PlayerDetected { false } else { inv };
        let found = match self.kind {
            EventKind::PlayerDetected => h.nearest_player(self.value),
            EventKind::ThreatDetected => h.nearest_threat(self.value),
            EventKind::TargetDetected => h.nearest_target(self.value),
            _ => match h.best_target() {
                Some(t) => t,
                None => return,
            },
        };
        if inv {
            if found.is_none() && self.sets_output() {
                m.entity.remove(self.output_slot);
            }
            self.result = found.is_none();
        } else {
            if found.is_some() && self.sets_output() {
                m.entity.set(found, self.output_slot, h.realtime());
            }
            self.result = found.is_some();
        }
    }
}
