//! `BaseAIEvent` and its subclasses (`TimerAIEvent` … `IsBlindedAIEvent`): one struct, the
//! subclass as [`EventKind`] and its proto parameter. The `Execute` overrides live in
//! `event_exec` / `event_input`.

use rsf_proto::generated::protobuf as pb;

use crate::events::Trigger;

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

/// `BaseAIEvent.ExecuteRate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExecuteRate {
    Slow,
    #[default]
    Normal,
    Fast,
    VeryFast,
}

impl EventKind {
    /// port: BaseAIEvent.set_Rate — each subclass constructor's `base.Rate = …` (all 27 checked).
    pub fn rate(self) -> ExecuteRate {
        use EventKind::*;
        match self {
            AttackTick => ExecuteRate::VeryFast,
            Timer | StateError | Attacked | StateFinished | InAttackRange | HealthBelow | InRange | PerformedAttack | IsVisible
            | IsMounted | Chance | TargetLost | TimeSinceThreat | OnPositionMemorySet | AggressionTimer | Reloading
            | InRangeOfHome | IsBlinded => ExecuteRate::Fast,
            PlayerDetected | TirednessAbove | HungerAbove | ThreatDetected | TargetDetected => ExecuteRate::Slow,
            AmmoBelow | BestTargetDetected | And => ExecuteRate::Normal,
        }
    }
}

/// One `BaseAIEvent` instance. `value` = the subclass's proto parameter (range, chance, …);
/// `value_max` = Timer's `durationMax`.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// port: BaseAIEvent.get_EventType
    /// port: BaseAIEvent.set_EventType
    pub kind: EventKind,
    /// port: BaseAIEvent.get_ID
    /// port: BaseAIEvent.set_ID
    pub id: i32,
    /// port: BaseAIEvent.get_TriggerStateContainerID
    /// port: BaseAIEvent.set_TriggerStateContainerID
    pub trigger: i32,
    /// port: BaseAIEvent.get_Inverted
    /// port: BaseAIEvent.set_Inverted
    pub inverted: bool,
    /// port: BaseAIEvent.get_InputEntityMemorySlot
    /// port: BaseAIEvent.set_InputEntityMemorySlot
    pub input_slot: i32,
    /// port: BaseAIEvent.get_OutputEntityMemorySlot
    /// port: BaseAIEvent.set_OutputEntityMemorySlot
    pub output_slot: i32,
    /// port: BaseAIEvent.get_Owner — 0 until `init` (the design parse has no owner).
    /// port: BaseAIEvent.set_Owner
    pub owner: u64,
    pub value: f32,
    pub value_max: f32,
    pub execute_timer: f32,
    pub delta_time: f32,
    /// port: BaseAIEvent.get_ShouldExecute
    /// port: BaseAIEvent.set_ShouldExecute
    pub should_execute: bool,
    /// port: BaseAIEvent.get_Result
    /// port: BaseAIEvent.set_Result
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
            owner: 0,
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

    /// port: BaseAIEvent.Init(Int32,Int32,BaseEntity,Int32,Int32,Boolean)
    pub fn init(&mut self, trigger: i32, id: i32, owner: u64, input_slot: i32, output_slot: i32, inverted: bool) {
        self.trigger = trigger;
        self.id = id;
        self.owner = owner;
        self.input_slot = input_slot;
        self.output_slot = output_slot;
        self.inverted = inverted;
    }

    /// port: BaseAIEvent.Init(AIEventData,BaseEntity)
    pub fn init_from(&mut self, d: &pb::AIEventData, owner: u64) {
        self.init(d.trigger_state_container, d.id, owner, d.input_memory_slot, d.output_memory_slot, d.inverted);
    }

    /// port: BaseAIEvent.HasValidTriggerState
    pub fn has_valid_trigger(&self) -> bool {
        self.trigger != -1
    }

    /// port: BaseAIEvent.ShouldSetOutputEntityMemory
    pub(crate) fn sets_output(&self) -> bool {
        self.output_slot > -1
    }

    /// port: BaseAIEvent.get_Rate — set once by each subclass constructor.
    pub fn rate(&self) -> ExecuteRate {
        self.kind.rate()
    }

    /// port: BaseAIEvent.get_ExecutionRate
    pub fn execution_rate(&self) -> f32 {
        match self.rate() {
            ExecuteRate::Slow => 1.0,
            ExecuteRate::Normal => 0.5,
            ExecuteRate::Fast => 0.25,
            ExecuteRate::VeryFast => 0.1,
        }
    }

    /// port: BaseAIEvent.Reset
    /// With the Timer ([`Self::timer_reset`]) / Attacked / PerformedAttack overrides.
    pub fn reset(&mut self, time: f32, range: &mut dyn FnMut(f32, f32) -> f32) {
        self.execute_timer = 0.0;
        self.delta_time = 0.0;
        self.result = false;
        match self.kind {
            EventKind::Timer => self.timer_reset(range),
            EventKind::Attacked | EventKind::PerformedAttack => self.last_execute_time = time,
            _ => {}
        }
    }

    /// port: TimerAIEvent.Reset — after `base.Reset()`: `Random.Range(DurationMin, DurationMax)`, elapsed 0.
    pub fn timer_reset(&mut self, range: &mut dyn FnMut(f32, f32) -> f32) {
        self.current_duration = range(self.value, self.value_max);
        self.elapsed = 0.0;
    }

    /// port: BaseAIEvent.Tick
    pub fn tick(&mut self, delta: f32) {
        self.delta_time += delta;
        self.execute_timer += delta;
        self.should_execute = self.execute_timer >= self.execution_rate();
        if self.should_execute {
            self.execute_timer = 0.0;
        }
    }

    /// port: BaseAIEvent.PostExecute
    pub fn post_execute(&mut self) {
        self.delta_time = 0.0;
    }

    /// port: BaseAIEvent.TriggerStateChange
    /// The listener call (`EventTriggeredStateChange`) is the caller's: `AIEvents.Tick` hands
    /// this back and the brain applies it once the event borrow ends.
    pub fn trigger_state_change(&self, source_event_id: i32) -> Trigger {
        (self.trigger, source_event_id)
    }

    pub(crate) fn set(&mut self, flag: bool) {
        self.result = if self.inverted { !flag } else { flag };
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
