//! `FSMComponent` + `FSMStateBase` + `FSMTransitionBase`: a state tree whose leaf is the current
//! state; ancestors are containers whose transitions apply to every descendant. Graph built once
//! (each species' `InitShared`), run by [`Fsm::tick`]. States' behaviour and engine-reading
//! transitions belong to the [`Host`]; the generic guards live in [`trans`].

pub mod guards;
pub mod mount;
pub mod navready;
mod run;
pub mod states;
pub mod trans;

pub use trans::{Trans, TransKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StateId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TransId(pub u16);

/// `EFSMStateStatus` (flags).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Status(pub u8);

impl Status {
    pub const NONE: Self = Self(0);
    pub const SUCCESS: Self = Self(1);
    pub const FAILURE: Self = Self(2);
    /// `AddEndTransition`'s mask.
    pub const ANY: Self = Self(3);
}

/// What the FSM needs from its owner. `State`/`Leaf` are the host's state and transition kinds.
pub trait Host {
    type State;
    type Leaf;
    type Payload: Clone + Default;

    /// `Time.timeAsDouble`.
    fn now(&self) -> f64;
    /// `UnityEngine.Random.value`, drawn at `site` (vanilla's `Type.Method`).
    fn value(&mut self, site: &'static str) -> f32;
    /// `SenseComponent.ShouldRefreshFast`.
    fn should_refresh_fast(&mut self) -> bool;
    /// port: Rust.Ai.Gen2.FSMComponent.OnTicked
    fn on_ticked(&mut self, _dt: f32) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMComponent.OnTicked");
    }
    /// port: Rust.Ai.Gen2.FSMStateBase.OnStateEnter
    /// (the base returns `None`; each state's override is the host's.)
    fn enter(&mut self, name: &str, state: &mut Self::State, payload: &Self::Payload) -> Status;
    /// port: Rust.Ai.Gen2.FSMStateBase.OnStateUpdate
    fn update(&mut self, name: &str, state: &mut Self::State, dt: f32) -> Status;
    /// port: Rust.Ai.Gen2.FSMStateBase.OnStateExit
    fn exit(&mut self, name: &str, state: &mut Self::State);
    fn eval(&mut self, leaf: &mut Self::Leaf, payload: &mut Self::Payload) -> bool;
    /// Vanilla's class declaring the leaf's `EvaluateInternal` (`EvaluateAtInterval` when slow).
    fn leaf_class(_leaf: &Self::Leaf) -> &'static str {
        ""
    }
    /// Oracle hooks: a guard's `EvaluateInternal` (class as vanilla's probe names it) begins / returns
    /// its un-inverted result; `SetState` begins / returns.
    fn eval_begin(&mut self, _class: &'static str) {}
    fn eval_end(&mut self, _ret: bool) {}
    fn set_state_begin(&mut self, _name: &str) {}
    fn set_state_end(&mut self) {}
    fn leaf_enter(&mut self, _leaf: &mut Self::Leaf) {}
    fn leaf_exit(&mut self, _leaf: &mut Self::Leaf) {}
    fn leaf_taken(&mut self, _leaf: &mut Self::Leaf) {}
    /// `Trans_Dead.OnTransitionTaken` from state `from` (its log: [`trans::dead_warning`]).
    fn dead_taken(&mut self, _from: &str) {}
    fn leaf_confirmed(&mut self, _leaf: &mut Self::Leaf) {}
    /// port: Rust.Ai.Gen2.FSMComponent.RedirectStateChange
    fn redirect(&mut self, to: StateId) -> StateId {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMComponent.RedirectStateChange");
        to
    }
    /// A state became current (for traces and the wire's state-entry pins).
    fn entered(&mut self, _name: &str) {}
}

pub struct StateNode<S> {
    /// port: Rust.Ai.Gen2.FSMStateBase.get_Name
    /// port: Rust.Ai.Gen2.FSMStateBase.set_Name
    /// Set by the builder; unset, vanilla's default is [`default_state_name`].
    pub name: String,
    pub parent: Option<StateId>,
    pub data: S,
    pub transitions: Vec<(TransId, StateId)>,
    /// `(guard, dst, mask)`: `AddEndTransition` = ANY, `AddFailureTransition` = FAILURE.
    pub end: Vec<(Option<TransId>, StateId, Status)>,
}

pub struct Fsm<H: Host> {
    pub states: Vec<StateNode<H::State>>,
    pub trans: Vec<Trans<H::Leaf, H::Payload>>,
    /// port: Rust.Ai.Gen2.FSMComponent.get_CurrentState
    /// port: Rust.Ai.Gen2.FSMComponent.set_CurrentState
    pub current: Option<StateId>,
    pub running: bool,
    /// port: Rust.Ai.Gen2.FSMComponent.set_LastTickTime
    /// `_lastTickTime`; the getter is [`Fsm::last_tick_time`].
    pub last_tick: Option<f64>,
    pub next_refresh: f64,
    /// `sameFrameStateChangesHistory`.
    pub history: Vec<StateId>,
    pub pending: Option<(StateId, H::Payload, Option<TransId>)>,
    /// The last transition taken ([`Fsm::describe`]; `rsf.ai.trace`'s `via`).
    pub taken: Option<TransId>,
}

/// `maxStateChangesPerTick`.
pub const MAX_STATE_CHANGES: usize = 3;
/// `FSMComponent.maxRefreshIntervalSeconds`.
pub const SLOW_REFRESH: f64 = 0.5;

impl<H: Host> Default for Fsm<H> {
    fn default() -> Self {
        Self {
            states: Vec::new(),
            trans: Vec::new(),
            current: None,
            running: false,
            last_tick: None,
            next_refresh: 0.0,
            history: Vec::new(),
            pending: None,
            taken: None,
        }
    }
}

impl<H: Host> Fsm<H> {
    pub fn state(&mut self, name: &str, data: H::State) -> StateId {
        self.states.push(StateNode { name: name.into(), parent: None, data, transitions: Vec::new(), end: Vec::new() });
        StateId(self.states.len() as u16 - 1)
    }

    /// port: Rust.Ai.Gen2.FSMTransitionBase.Init
    /// (`Init(owner)` only binds `Owner`; ours has none: the host answers for it.)
    pub fn guard(&mut self, kind: TransKind<H::Leaf, H::Payload>) -> TransId {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMTransitionBase.Init");
        self.trans.push(Trans { inverted: false, kind });
        TransId(self.trans.len() as u16 - 1)
    }

    /// port: Rust.Ai.Gen2.FSMTransitionBase.op_OnesComplement
    /// `~t`: flips `Inverted` in place, as vanilla's operator does.
    pub fn not(&mut self, t: TransId) -> TransId {
        let tr = &mut self.trans[t.0 as usize];
        tr.inverted = !tr.inverted;
        t
    }

    /// port: Rust.Ai.Gen2.FSMTransitionBase.op_BitwiseAnd
    pub fn and(&mut self, parts: &[TransId]) -> TransId {
        self.guard(TransKind::And(parts.to_vec()))
    }

    /// port: Rust.Ai.Gen2.FSMTransitionBase.op_BitwiseOr
    pub fn or(&mut self, parts: &[TransId]) -> TransId {
        self.guard(TransKind::Or(parts.to_vec()))
    }

    /// port: Rust.Ai.Gen2.FSMStateBase.AddChild
    pub fn child(&mut self, parent: StateId, kid: StateId) -> StateId {
        self.states[kid.0 as usize].parent = Some(parent);
        kid
    }

    /// port: Rust.Ai.Gen2.FSMStateBase.AddChildren
    pub fn children(&mut self, parent: StateId, kids: &[StateId]) {
        for &k in kids {
            self.child(parent, k);
        }
    }

    /// port: Rust.Ai.Gen2.FSMStateBase.AddTickTransition
    pub fn tick_to(&mut self, from: StateId, to: StateId, t: TransId) {
        self.states[from.0 as usize].transitions.push((t, to));
    }

    /// port: Rust.Ai.Gen2.FSMStateBase.AddTickBranchingTrans
    /// `shared & t2` → `dst2` first, then `shared` → `dst1`.
    pub fn branch_to(&mut self, from: StateId, dst1: StateId, shared: TransId, dst2: StateId, t2: TransId) {
        let both = self.and(&[shared, t2]);
        self.tick_to(from, dst2, both);
        self.tick_to(from, dst1, shared);
    }

    /// port: Rust.Ai.Gen2.FSMStateBase.AddEndTransition
    pub fn end_to(&mut self, from: StateId, to: StateId, t: Option<TransId>) {
        self.states[from.0 as usize].end.push((t, to, Status::ANY));
    }

    /// port: Rust.Ai.Gen2.FSMStateBase.AddFailureTransition
    pub fn fail_to(&mut self, from: StateId, to: StateId, t: Option<TransId>) {
        self.states[from.0 as usize].end.push((t, to, Status::FAILURE));
    }

    pub fn current_name(&self) -> Option<&str> {
        self.current.map(|s| self.states[s.0 as usize].name.as_str())
    }

    pub fn find(&self, name: &str) -> Option<StateId> {
        self.states.iter().position(|s| s.name == name).map(|i| StateId(i as u16))
    }

    /// port: Rust.Ai.Gen2.FSMStateBase.FindAncestry
    /// port: Rust.Ai.Gen2.FSMStateBase.FindAncestryRecursive
    /// Root first, `s` last.
    pub fn ancestry(&self, s: StateId) -> Vec<StateId> {
        // FindAncestry always recurses once (FindAncestryRecursive): this loop is both
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMStateBase.FindAncestry");
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMStateBase.FindAncestryRecursive");
        let mut v = vec![s];
        let mut p = self.states[s.0 as usize].parent;
        while let Some(x) = p {
            v.push(x);
            p = self.states[x.0 as usize].parent;
        }
        v.reverse();
        v
    }

    /// port: Rust.Ai.Gen2.FSMComponent.ForceTickOnTheNextUpdate
    pub fn force_tick(&mut self) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.FSMComponent.ForceTickOnTheNextUpdate");
        self.next_refresh = 0.0;
    }

    /// port: Rust.Ai.Gen2.FSMComponent.SetFsmActive
    /// Returns the work-queue change: Some(true) = `workQueue.Add`, Some(false) = `Remove`.
    pub fn set_active(&mut self, active: bool) -> Option<bool> {
        if active == self.running {
            return None;
        }
        self.running = active;
        if active {
            self.last_tick = None;
        }
        Some(active)
    }

    /// port: Rust.Ai.Gen2.FSMComponent.DestroyShared
    /// (server only; then `base.DestroyShared()`.)
    pub fn destroy_shared(&mut self) -> Option<bool> {
        self.set_active(false)
    }

    /// port: Rust.Ai.Gen2.FSMComponent.get_LastTickTime
    pub fn last_tick_time(&mut self, now: f64) -> f64 {
        *self.last_tick.get_or_insert(now)
    }

    /// port: Rust.Ai.Gen2.FSMComponent.get_RefreshInterval
    /// `fast` = `Senses.ShouldRefreshFast`.
    pub fn refresh_interval(fast: bool) -> f32 {
        if fast { 0.0 } else { SLOW_REFRESH as f32 }
    }

    /// port: Rust.Ai.Gen2.FSMStateBase.Clone
    /// `MemberwiseClone` (parent and data kept) with empty transition lists.
    pub fn clone_state(&mut self, s: StateId) -> StateId
    where
        H::State: Clone,
    {
        let n = &self.states[s.0 as usize];
        let node = StateNode { name: n.name.clone(), parent: n.parent, data: n.data.clone(), transitions: Vec::new(), end: Vec::new() };
        self.states.push(node);
        StateId(self.states.len() as u16 - 1)
    }
}

/// `FSMStateBase.Name`'s default: the class name without `State_`.
pub fn default_state_name(class: &str) -> String {
    class.replace("State_", "")
}
