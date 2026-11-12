//! `BaseAIEvent` and its subclasses (`TimerAIEvent` … `IsBlindedAIEvent`): one struct, the
//! subclass as [`EventKind`] and its proto parameter.

use rsf_proto::generated::protobuf as pb;

use crate::host::Host;
use crate::memory::Memory;

/// `AIEventType`, in vanilla's enum order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Timer, PlayerDetected, StateError, Attacked, StateFinished, InAttackRange, HealthBelow, InRange,
    PerformedAttack, TirednessAbove, HungerAbove, ThreatDetected, TargetDetected, AmmoBelow,
    BestTargetDetected, IsVisible, AttackTick, IsMounted, And, Chance, TargetLost, TimeSinceThreat,
    OnPositionMemorySet, AggressionTimer, Reloading, InRangeOfHome, IsBlinded,
}

const KINDS: [EventKind; 27] = {
    use EventKind::*;
    [
        Timer, PlayerDetected, StateError, Attacked, StateFinished, InAttackRange, HealthBelow, InRange,
        PerformedAttack, TirednessAbove, HungerAbove, ThreatDetected, TargetDetected, AmmoBelow,
        BestTargetDetected, IsVisible, AttackTick, IsMounted, And, Chance, TargetLost, TimeSinceThreat,
        OnPositionMemorySet, AggressionTimer, Reloading, InRangeOfHome, IsBlinded,
    ]
};

/// `StateStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Finished,
    Error,
}

impl EventKind {
    /// The subclass's `Rate` → `ExecutionRate` seconds.
    fn rate(self) -> f32 {
        use EventKind::*;
        match self {
            AttackTick => 0.1,
            Timer | StateError | Attacked | StateFinished | InAttackRange | HealthBelow | InRange | PerformedAttack | IsVisible
            | IsMounted | Chance | TargetLost | TimeSinceThreat | OnPositionMemorySet | AggressionTimer | Reloading
            | InRangeOfHome | IsBlinded => 0.25,
            PlayerDetected | TirednessAbove | HungerAbove | ThreatDetected | TargetDetected => 1.0,
            AmmoBelow | BestTargetDetected | And => 0.5,
        }
    }
}

/// One `BaseAIEvent` instance. `value` = the subclass's proto parameter (range, chance, …);
/// `value_max` = Timer's `durationMax`.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub id: i32,
    pub trigger: i32,
    pub inverted: bool,
    pub input_slot: i32,
    pub output_slot: i32,
    pub value: f32,
    pub value_max: f32,
    pub execute_timer: f32,
    pub delta_time: f32,
    pub should_execute: bool,
    pub result: bool,
    /// Timer: `currentDuration`, `elapsedDuration`.
    pub current_duration: f32,
    pub elapsed: f32,
    /// Attacked / PerformedAttack: `lastExecuteTime`.
    pub last_execute_time: f32,
}

impl Event {
    /// port: BaseAIEvent.CreateEvent
    /// Plus each subclass's `Init(AIEventData, owner)`.
    pub fn from_proto(d: &pb::AIEventData) -> Option<Self> {
        let kind = usize::try_from(d.event_type).ok().and_then(|i| KINDS.get(i).copied())?;
        let (value, value_max) = match kind {
            EventKind::Timer => d.timer_data.as_ref().map_or((0.0, 0.0), |t| (t.duration, t.duration_max)),
            _ => (param(d, kind), 0.0),
        };
        Some(Self {
            kind,
            id: d.id,
            trigger: d.trigger_state_container,
            inverted: d.inverted,
            input_slot: d.input_memory_slot,
            output_slot: d.output_memory_slot,
            value,
            value_max,
            execute_timer: 0.0,
            delta_time: 0.0,
            should_execute: false,
            result: false,
            current_duration: 0.0,
            elapsed: 0.0,
            last_execute_time: f32::NEG_INFINITY,
        })
    }

    pub fn has_valid_trigger(&self) -> bool {
        self.trigger != -1
    }

    pub(crate) fn sets_output(&self) -> bool {
        self.output_slot > -1
    }

    /// port: BaseAIEvent.Reset
    /// With the Timer / Attacked / PerformedAttack overrides.
    pub fn reset(&mut self, time: f32, range: &mut dyn FnMut(f32, f32) -> f32) {
        self.execute_timer = 0.0;
        self.delta_time = 0.0;
        self.result = false;
        match self.kind {
            EventKind::Timer => {
                self.current_duration = range(self.value, self.value_max);
                self.elapsed = 0.0;
            }
            EventKind::Attacked | EventKind::PerformedAttack => self.last_execute_time = time,
            _ => {}
        }
    }

    /// port: BaseAIEvent.Tick
    pub fn tick(&mut self, delta: f32) {
        self.delta_time += delta;
        self.execute_timer += delta;
        self.should_execute = self.execute_timer >= self.kind.rate();
        if self.should_execute {
            self.execute_timer = 0.0;
        }
    }

    /// port: BaseAIEvent.PostExecute
    pub fn post_execute(&mut self) {
        self.delta_time = 0.0;
    }

    pub(crate) fn set(&mut self, flag: bool) {
        self.result = if self.inverted { !flag } else { flag };
    }

    /// port: BaseAIEvent.Execute
    /// Every subclass's override; `owner` = `Owner`, `aggro` = `senses.TimeInAgressiveState`.
    pub fn execute(&mut self, h: &mut dyn Host, m: &mut Memory, owner: u64, aggro: f32, status: Status) {
        use EventKind::*;
        let inv = self.inverted;
        match self.kind {
            Timer => {
                self.result = inv;
                self.elapsed += self.delta_time;
                if self.elapsed >= self.current_duration {
                    self.result = !inv;
                }
            }
            And => self.result = false,
            StateError => self.result = if status == Status::Error { !inv } else { inv },
            StateFinished => self.result = if status == Status::Finished { !inv } else { inv },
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
            AmmoBelow => {
                self.result = inv;
                if let Some(f) = h.ammo_fraction() {
                    self.set(f < self.value);
                }
            }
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

fn param(d: &pb::AIEventData, kind: EventKind) -> f32 {
    use EventKind::*;
    let v = match kind {
        PlayerDetected => d.player_detected_data.as_ref().map(|x| x.range),
        HealthBelow => d.health_below_data.as_ref().map(|x| x.health_fraction),
        InRange => d.in_range_data.as_ref().map(|x| x.range),
        HungerAbove => d.hunger_above_data.as_ref().map(|x| x.value),
        TirednessAbove => d.tiredness_above_data.as_ref().map(|x| x.value),
        ThreatDetected => d.threat_detected_data.as_ref().map(|x| x.range),
        TargetDetected => d.target_detected_data.as_ref().map(|x| x.range),
        AmmoBelow => d.ammo_below_data.as_ref().map(|x| x.value),
        Chance => d.chance_data.as_ref().map(|x| x.value),
        TimeSinceThreat => d.time_since_threat_data.as_ref().map(|x| x.value),
        AggressionTimer => d.aggression_timer_data.as_ref().map(|x| x.value),
        InRangeOfHome => d.in_range_of_home_data.as_ref().map(|x| x.range),
        _ => None,
    };
    v.unwrap_or(0.0)
}
