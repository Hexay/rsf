//! `BaseAIBrain`'s design-driven loop: `Think`, `SwitchToState`, `EventTriggeredStateChange`, the
//! aggression timer and blinding. State bodies live behind [`Bodies`] (per brain class).

use crate::design::{AiState, Design};
use crate::event::Status;
use crate::events;
use crate::host::Host;
use crate::memory::Memory;
use crate::nav::Npc;

/// A brain class's `AddStates` set: the `BasicAIState` overrides it registers.
pub trait Bodies {
    /// `states.ContainsKey`.
    fn has(&self, s: AiState) -> bool;
    /// port: BaseAIBrain+BasicAIState.CanEnter
    fn can_enter(&mut self, _s: AiState, _core: &Core, _h: &mut dyn Npc) -> bool {
        true
    }
    /// port: BaseAIBrain+BasicAIState.CanInterrupt
    fn can_interrupt(&mut self, _s: AiState, _core: &Core, _h: &mut dyn Npc) -> bool {
        true
    }
    /// port: BaseAIBrain+BasicAIState.CanLeave
    fn can_leave(&mut self, s: AiState, core: &Core, h: &mut dyn Npc) -> bool {
        self.can_interrupt(s, core, h)
    }
    /// port: BaseAIBrain+BasicAIState.AgrresiveState
    fn aggressive(&self, s: AiState) -> bool;
    fn enter(&mut self, s: AiState, core: &mut Core, h: &mut dyn Npc);
    fn leave(&mut self, s: AiState, core: &mut Core, h: &mut dyn Npc);
    fn think(&mut self, s: AiState, delta: f32, core: &mut Core, h: &mut dyn Npc) -> Status;
    /// `OnStateChanged` (the AIState overload's switches only).
    fn on_state_changed(&mut self, _s: AiState, _h: &mut dyn Npc) {}
}

/// Brain state the bodies may read and write.
#[derive(Debug, Clone, Default)]
pub struct Core {
    pub owner: u64,
    /// port: BaseAIBrain.get_AIDesign
    /// port: BaseAIBrain.set_AIDesign
    pub design: Design,
    /// `Events.Memory`.
    pub memory: Memory,
    /// port: BaseAIBrain.get_Events — the container `Events.Init` loaded: index into `design.containers`.
    /// port: BaseAIBrain.set_Events
    pub events_of: Option<usize>,
    /// port: BaseAIBrain.get_CurrentState
    /// port: BaseAIBrain.set_CurrentState
    pub current: Option<AiState>,
    pub current_container: i32,
    /// port: BaseAIBrain.get_Age
    /// port: BaseAIBrain.set_Age
    pub age: f32,
    pub last_think_time: f32,
    pub think_rate: f32,
    pub sleeping: bool,
    pub disabled: bool,
    /// `Senses.TimeInAgressiveState`.
    pub time_in_aggressive: f32,
    pub can_be_blinded: bool,
    pub unblind_time: f32,
    /// port: BaseAIBrain.get_PathFinder
    /// port: BaseAIBrain.set_PathFinder
    /// `PathFinder != null`: false while `LoadAIDesign` enters the default state (ScientistBrain
    /// assigns it after `base.InitializeAI`).
    pub path_finder: bool,
    pub heal_below_health_fraction: f32,
    pub heal_chance: f32,
    /// State entries so far (traces and the oracle's stale-field rule).
    pub switches: u32,
}

impl Core {
    /// port: BaseAIBrain+BasicAIState.IsInState
    /// port: BaseAIBrain+BasicAIState.get_StateType — states are keyed by it ([`AiState`]).
    /// port: BaseAIBrain+BasicAIState.set_StateType
    pub fn is_in_state(&self, s: AiState) -> bool {
        self.current == Some(s)
    }

    /// port: BaseAIBrain.Blinded
    pub fn blinded(&self, time: f32) -> bool {
        time < self.unblind_time
    }
}

pub struct Brain<B> {
    pub core: Core,
    pub bodies: B,
}

impl<B: Bodies> Brain<B> {
    /// port: BaseAIBrain.ShouldServerThink
    /// `ThinkMode.Interval` (HumanNPC brains): due once `Time.time` passes the rate.
    pub fn should_server_think(&self, time: f32) -> bool {
        time > self.core.last_think_time + self.core.think_rate
    }

    /// port: BaseAIBrain.LoadAIDesign
    /// `AIDesign.Load` resets every container's events (each Timer draws), then the default
    /// container's state is entered (its events reset again).
    pub fn load_design(&mut self, design: Design, h: &mut dyn Npc) {
        let available = std::mem::take(&mut self.core.design.available_states);
        self.core.design = Design { available_states: available, ..design };
        let time = h.time();
        self.core.design.reset_all(time, &mut |a, b| h.range("TimerAIEvent.Reset", a, b));
        if let Some(ci) = self.core.design.default_state_container()
            && let Some(s) = self.core.design.containers[ci].state
        {
            let id = self.core.design.containers[ci].id;
            self.switch_to_state(s, id, h);
        }
    }

    /// port: BaseAIBrain.DoThink
    pub fn do_think(&mut self, h: &mut dyn Npc) {
        let delta = h.time() - self.core.last_think_time;
        self.think(delta, h);
    }

    /// port: BaseAIBrain.Think
    /// `UseAIDesign` brains. Gotcha: `lastThinkTime` is written before the sleeping check, so a
    /// sleeping brain's next delta stays one rate.
    // TODO: call brain_life::update_group after senses_update (needs a Life + LifeHost here).
    pub fn think(&mut self, delta: f32, h: &mut dyn Npc) {
        if !h.ai_think() {
            return;
        }
        self.core.last_think_time = h.time();
        if self.core.sleeping || self.core.disabled {
            return;
        }
        self.core.age += delta;
        h.senses_update();
        let Some(cur) = self.core.current else { return };
        self.update_aggression_timer(delta);
        let status = self.bodies.think(cur, delta, &mut self.core, h);
        let Some(ci) = self.core.events_of else { return };
        let (owner, aggro) = (self.core.owner, self.core.time_in_aggressive);
        let core = &mut self.core;
        let hit = events::tick(&mut core.design.containers[ci].events, h as &mut dyn Host, &mut core.memory, owner, aggro, delta, status);
        if let Some((to, _source)) = hit {
            self.event_triggered_state_change(to, h);
        }
    }

    /// port: BaseAIBrain.UpdateAgressionTimer
    fn update_aggression_timer(&mut self, delta: f32) {
        let c = &mut self.core;
        match c.current {
            Some(s) if self.bodies.aggressive(s) => c.time_in_aggressive += delta,
            _ => c.time_in_aggressive = 0.0,
        }
    }

    /// port: BaseAIBrain.EventTriggeredStateChange
    pub fn event_triggered_state_change(&mut self, container: i32, h: &mut dyn Npc) {
        if container == -1 {
            return;
        }
        let Some(ci) = self.core.design.container(container) else { return };
        if let Some(s) = self.core.design.containers[ci].state {
            self.switch_to_state(s, container, h);
        }
    }

    /// port: BaseAIBrain.SwitchToState(AIState,int)
    /// The AIState overload: the switch, then `OnStateChanged` when it happened.
    pub fn switch_to_state(&mut self, s: AiState, container: i32, h: &mut dyn Npc) -> bool {
        let ok = self.switch_state(s, container, h);
        if ok {
            self.bodies.on_state_changed(s, h);
        }
        ok
    }

    /// The BasicAIState overload; `UseAIDesign` lets a state re-enter itself.
    fn switch_state(&mut self, s: AiState, container: i32, h: &mut dyn Npc) -> bool {
        if !self.bodies.has(s) || !self.bodies.can_enter(s, &self.core, h) {
            return false;
        }
        if let Some(cur) = self.core.current {
            if !self.bodies.can_leave(cur, &self.core, h) {
                return false;
            }
            self.bodies.leave(cur, &mut self.core, h);
        }
        self.add_events(container, h);
        self.core.switches += 1;
        self.core.current = Some(s);
        self.bodies.enter(s, &mut self.core, h);
        self.core.current_container = container;
        true
    }

    /// port: AIEvents.Init
    /// port: BaseAIBrain.AddEvents
    /// Via `BaseAIBrain.AddEvents`: each event of the container is `Reset` (a Timer redraws), the
    /// owner goes to entity slot 4. Gotcha: an unknown container id throws in vanilla
    /// (`stateContainer.InputMemorySlot` on null) after the old state left.
    fn add_events(&mut self, container: i32, h: &mut dyn Npc) {
        let c = &mut self.core;
        c.events_of = c.design.container(container);
        if let Some(ci) = c.events_of {
            let time = h.time();
            let mut draw = |a: f32, b: f32| h.range("TimerAIEvent.Reset", a, b);
            for e in &mut c.design.containers[ci].events {
                e.reset(time, &mut draw);
            }
        }
        let rt = h.realtime();
        c.memory.entity.set(Some(c.owner), 4, rt);
    }

    /// port: BaseAIBrain.SetBlinded
    pub fn set_blinded(&mut self, duration: f32, h: &mut dyn Npc) {
        let time = h.time();
        if !self.core.can_be_blinded || self.core.blinded(time) {
            return;
        }
        self.core.unblind_time = time + duration;
        if self.bodies.has(AiState::Blinded)
            && let Some(ci) = self.core.design.first_of(AiState::Blinded)
        {
            let id = self.core.design.containers[ci].id;
            self.switch_state(AiState::Blinded, id, h);
        }
    }
}
