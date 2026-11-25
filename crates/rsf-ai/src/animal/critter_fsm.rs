//! `CritterAnimalFSM`'s remaining members (Deactivate's update and flag, `State_Idle`, its hearing
//! guard, the overridable state accessors, `OnDied`) and `FrogFSM`'s overrides. The shared
//! `Trans_NoPlayerConnectionsInRange` body is [`NoPlayerConnections`].

use super::critter::Hearing;
use super::critter_states::CritterEnv;
use crate::fsm::{Fsm, Host, Status, TransId, TransKind};
use crate::math::V3;
use crate::timer::{TimeSince, TimeUntil};

/// What these members need beyond [`CritterEnv`].
pub trait CritterFsmEnv: CritterEnv {
    /// `Agent.Pause(state)` / `Agent.Unpause(state)`.
    fn agent_pause(&mut self);
    fn agent_unpause(&mut self);
}

/// `Agent.destinationWS` / `Frog.SetNavTarget`.
pub trait FrogEnv {
    fn agent_destination_ws(&mut self) -> V3;
    fn set_nav_target(&mut self, target: V3);
}

/// `BaseNetworkable.HasCloseConnections(p, radius)`.
pub trait ConnectionsEnv {
    fn has_close_connections(&mut self, p: V3, radius: f32) -> bool;
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM+State_Deactivate.OnStateUpdate
pub fn deactivate_update() -> Status {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+State_Deactivate.OnStateUpdate");
    Status::NONE
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM+State_Deactivate.SetDeactivated
pub fn set_deactivated(env: &mut impl CritterFsmEnv, toggle: bool) {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+State_Deactivate.SetDeactivated");
    env.set_deactivated_flag(toggle);
    if toggle {
        env.agent_pause();
    } else {
        env.agent_unpause();
    }
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM+Trans_LoudNoiseNearby.EvaluateInternal
pub fn loud_noise_nearby(hearing: &Hearing, now: f32) -> bool {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+Trans_LoudNoiseNearby.EvaluateInternal");
    hearing.recently_heard_loud_noise(now)
}

/// `CritterAnimalFSM.State_Idle` (FrogFSM's `stopIdle`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StopIdle {
    pub idle_duration_range: [f32; 2],
    pub idle_end_time: TimeUntil,
}

impl Default for StopIdle {
    fn default() -> Self {
        Self { idle_duration_range: [3.0, 8.0], idle_end_time: TimeUntil::default() }
    }
}

impl StopIdle {
    /// port: Rust.Ai.Gen2.CritterAnimalFSM+State_Idle.OnStateEnter
    pub fn enter(&mut self, env: &mut impl CritterEnv) -> Status {
        env.reset_path();
        let d = env.draw_range("CritterAnimalFSM+State_Idle.OnStateEnter", self.idle_duration_range[0], self.idle_duration_range[1]);
        self.idle_end_time.set(env.now() as f32, d);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.CritterAnimalFSM+State_Idle.OnStateUpdate
    pub fn update(&self, now: f32) -> Status {
        if self.idle_end_time.get(now) <= 0.0 { Status::SUCCESS } else { Status::NONE }
    }
}

/// The idle state a critter graph uses (`idle`'s override).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleState {
    /// `randomIdle` (`State_PlayRandomAnimation`).
    RandomIdle,
    /// FrogFSM's `stopIdle` ([`StopIdle`]).
    StopIdle,
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM.get_idle
pub fn critter_idle() -> IdleState {
    IdleState::RandomIdle
}

/// port: Rust.Ai.Gen2.FrogFSM.get_idle
pub fn frog_idle() -> IdleState {
    IdleState::StopIdle
}

/// The interest state and guard a critter graph uses (`interested`, `interestedTransition`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterestSlot {
    /// The class's own `_interested` / `_interestedTransition` (no subclass overrides them).
    Own,
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM.get_interested
pub fn critter_interested() -> InterestSlot {
    InterestSlot::Own
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM.get_interestedTransition
pub fn critter_interested_transition() -> InterestSlot {
    InterestSlot::Own
}

/// `TickFSMWorkQueue`s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkQueue {
    /// `FSMComponent.defaultWorkQueue` (budget `AI.fsm_frametime`).
    Default,
    /// `CritterAnimalFSM.critterWorkQueue` (budget `AI.critters_frametime`).
    Critter,
}

/// port: Rust.Ai.Gen2.FSMComponent.get_workQueue
pub fn default_work_queue() -> WorkQueue {
    WorkQueue::Default
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM.get_workQueue
pub fn critter_work_queue() -> WorkQueue {
    WorkQueue::Critter
}

/// port: Rust.Ai.Gen2.CritterAnimalFSM.OnDied
/// `death` = its `DeathTrans`.
pub fn on_died<H: Host>(fsm: &mut Fsm<H>, now: f64, death: TransId, hit: H::Payload) -> bool {
    fsm.trigger(now, death, Some(hit));
    false
}

/// The `Init(owner)` pass of `InitShared` over the graph's `Trans_NoPlayerConnectionsInRange`s.
pub fn init_no_players<H: Host<Leaf = super::Leaf>>(fsm: &mut Fsm<H>, now: f32) {
    for t in &mut fsm.trans {
        if let TransKind::Leaf(super::Leaf::NoPlayerConnectionsInRange(n)) = &mut t.kind {
            n.init_critter(now);
        }
    }
}

/// port: Rust.Ai.Gen2.FrogFSM.OnTicked
/// After `base.OnTicked` (the FSM's).
pub fn frog_on_ticked(env: &mut impl FrogEnv) {
    let d = env.agent_destination_ws();
    env.set_nav_target(d);
}

/// port: Rust.Ai.Gen2.FrogFSM.get_Agent
/// `GetComponent<RustNavMeshAgent>()`, cached on first use.
pub fn frog_agent<A: Copy>(cache: &mut Option<A>, get: impl FnOnce() -> A) -> A {
    *cache.get_or_insert_with(get)
}

/// `Trans_NoPlayerConnectionsInRange` (critter: `check_timeout` 5; swimming: 10).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoPlayerConnections {
    pub no_players_in_range: bool,
    pub since_last_check: TimeSince,
    pub check_timeout: f32,
}

impl NoPlayerConnections {
    pub fn new(check_timeout: f32) -> Self {
        Self { no_players_in_range: false, since_last_check: TimeSince::default(), check_timeout }
    }

    /// port: Rust.Ai.Gen2.CritterAnimalFSM+Trans_NoPlayerConnectionsInRange.Init
    /// Then `base.Init(owner)`.
    pub fn init_critter(&mut self, now: f32) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.CritterAnimalFSM+Trans_NoPlayerConnectionsInRange.Init");
        self.since_last_check.set(now, 999.0);
    }

    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+Trans_NoPlayerConnectionsInRange.Init
    /// Then `base.Init(owner)`.
    pub fn init(&mut self, now: f32) {
        self.since_last_check.set(now, 999.0);
    }

    /// `timeSinceLastCheck >= checkTimeout`: the next evaluation queries the connections.
    pub fn due(&self, now: f32) -> bool {
        self.since_last_check.get(now) >= self.check_timeout
    }

    /// port: Rust.Ai.Gen2.SwimmingNPCFSM+Trans_NoPlayerConnectionsInRange.EvaluateInternal
    /// (the critter's is the same body; rsf-server's tagged fn calls this.)
    pub fn evaluate(&mut self, env: &mut impl ConnectionsEnv, now: f32, owner: V3) -> bool {
        if self.due(now) {
            self.no_players_in_range = !env.has_close_connections(owner, 128.0);
            self.since_last_check.set(now, 0.0);
        }
        self.no_players_in_range
    }
}
