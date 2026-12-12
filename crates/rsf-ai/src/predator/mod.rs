//! The Gen2 predator and sea-creature FSM graphs (`Wolf2FSM`, `TigerFSM`, `CrocodileFSM`,
//! `JellyfishFSM`, `SeaTurtleFSM`): their `InitShared` builders and outside triggers (`Hurt`,
//! `OnDied`, the wolf pack calls). States are named by vanilla's default (`Name` = class name
//! without `State_`) unless `InitShared` or the prefab (`_Name`: `WolfParams::names`,
//! `CrocParams::names`) sets one.
// TODO(exact): the tiger/jellyfish/turtle prefabs' serialized state `_Name`s

pub mod bodies;
pub mod croc;
pub mod dispatch;
pub mod hurt;
pub mod sea;
pub mod tiger;
pub mod wolf;

use crate::fsm::mount::DebugMove;
use crate::fsm::{Fsm, Host, StateId, TransId, TransKind, default_state_name};

/// A state's class (`State_*`); containers and `WaitForNavMesh` are `Nothing`. Fields are the
/// values `InitShared` sets in code (None = the prefab's).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Nothing,
    PlayRandomAnimation,
    Roam,
    Howl,
    CircleDynamic,
    Bark,
    Growl,
    ApproachFire,
    FleeFire,
    MoveToTarget { gait: Option<i32>, deceleration: Option<f32> },
    Attack,
    PlayAnimationRM,
    Circle { radius: Option<f32>, gait: Option<i32> },
    WolfHurt,
    Intimidated,
    Flee { distance: Option<f32>, desired: Option<f32> },
    Dead,
    ApproachFood,
    EatFood,
    PlayAnimLoop,
    AttackUnreachable,
    MoveToLastReachable { gait: i32 },
    FastSneak,
    Observe,
    DeadlyAttack,
    HurtWithAdditive,
    FleeToHide,
    AttackUnreachableWarped,
    DragCorpse,
    CrocCharge,
    CrocIntimidate,
    CrocTurn,
    AttackWithTracking,
    GoBackToWater,
    BringFoodBackToWater,
    TryAmbushUnderwater,
    MoveToBreakFoundation,
    /// `State_CrocBreakFoundation`: `bellyFlop`'s attack fields, radius 3, tracking 360 deg/s, no dodge.
    CrocBreakFoundation,
    /// `JellyfishFSM.State_Drift`.
    Drift,
    /// `SwimmingNPCFSM.State_RoamWater` / `State_Deactivate`.
    RoamWater,
    Deactivate,
    /// `SeaTurtleFSM.State_Flee`.
    TurtleFlee,
    /// `State_DebugMoveToPosition`.
    DebugMoveTo,
}

/// World-reading guards (`Trans_*`); the host answers them (`fsm::guards`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Leaf {
    IsNavmeshReady,
    HasTarget,
    SeesFood,
    /// `Trans_IsInWater_Slow`.
    IsInWater { min_depth: f32 },
    IsTargetInWater,
    TargetIsInSafeZone,
    TargetIsNearFire { only_close: bool },
    HasBlackboardBool { key: &'static str },
    BlackboardCounterGte { key: &'static str, min: i32 },
    /// Offset zero, no height limit (none of these graphs set them).
    TargetInRange { range: f32, predict: f32 },
    HasStraightPathToTarget,
    CrocHasStraightPathToTarget,
    TargetInFront { angle: f32 },
    /// `Trans_CanReachTarget_Slow`.
    CanReachTarget,
    IsHealthBelow { fraction: f32 },
    InitialAlliesNotFighting,
    IsWatchedByTarget { min_time: f32, require_aiming: bool, wants_watched: bool },
    IsInTargetViewCone { angle: f32 },
    IsTargetDown,
    IsSwimming,
    IsTargetTooFarFromWater { max: f32 },
    TooFarFromWater { max: f32 },
    IsTargetProtectedByMount,
    /// `Trans_IsTargetOnNavmesh_Slow`.
    IsTargetOnNavmesh,
    /// `SwimmingNPCFSM.Trans_NoPlayerConnectionsInRange` (its 10 s cache).
    NoPlayerConnectionsInRange(crate::animal::critter_fsm::NoPlayerConnections),
    /// `SeaTurtleFSM.Trans_RecentlyHurt`.
    RecentlyHurt { threshold: f32 },
    /// `SeaTurtleFSM.Trans_LoudNoiseNearby`.
    LoudNoiseNearby,
}

impl Leaf {
    /// Vanilla's transition class (`Host::leaf_class`).
    pub fn class(&self) -> &'static str {
        match self {
            Self::IsNavmeshReady => "Rust.Ai.Gen2.Trans_IsNavmeshReady",
            Self::HasTarget => "Rust.Ai.Gen2.Trans_HasTarget",
            Self::SeesFood => "Rust.Ai.Gen2.Trans_SeesFood",
            Self::IsInWater { .. } => "Rust.Ai.Gen2.Trans_IsInWater_Slow",
            Self::IsTargetInWater => "Rust.Ai.Gen2.Trans_IsTargetInWater",
            Self::TargetIsInSafeZone => "Rust.Ai.Gen2.Trans_TargetIsInSafeZone",
            Self::TargetIsNearFire { .. } => "Rust.Ai.Gen2.Trans_TargetIsNearFire",
            Self::HasBlackboardBool { .. } => "Rust.Ai.Gen2.Trans_HasBlackboardBool",
            Self::BlackboardCounterGte { .. } => "Rust.Ai.Gen2.Trans_BlackboardCounterGte",
            Self::TargetInRange { .. } => "Rust.Ai.Gen2.Trans_TargetInRange",
            Self::HasStraightPathToTarget => "Rust.Ai.Gen2.Trans_HasStraightPathToTarget",
            Self::CrocHasStraightPathToTarget => "Rust.Ai.Gen2.Trans_CrocHasStraightPathToTarget",
            Self::TargetInFront { .. } => "Rust.Ai.Gen2.Trans_TargetInFront",
            Self::CanReachTarget => "Rust.Ai.Gen2.Trans_CanReachTarget_Slow",
            Self::IsHealthBelow { .. } => "Rust.Ai.Gen2.Trans_IsHealthBelowPercentage",
            Self::InitialAlliesNotFighting => "Rust.Ai.Gen2.Trans_InitialAlliesNotFighting",
            Self::IsWatchedByTarget { .. } => "Rust.Ai.Gen2.Trans_IsWatchedByTarget",
            Self::IsInTargetViewCone { .. } => "Rust.Ai.Gen2.Trans_IsInTargetViewCone",
            Self::IsTargetDown => "Rust.Ai.Gen2.Trans_IsTargetDown",
            Self::IsSwimming => "Rust.Ai.Gen2.Trans_IsSwimming",
            Self::IsTargetTooFarFromWater { .. } => "Rust.Ai.Gen2.Trans_IsTargetTooFarFromWater",
            Self::TooFarFromWater { .. } => "Rust.Ai.Gen2.Trans_TooFarFromWater",
            Self::IsTargetProtectedByMount => "Rust.Ai.Gen2.Trans_IsTargetProtectedByMount",
            Self::IsTargetOnNavmesh => "Rust.Ai.Gen2.Trans_IsTargetOnNavmesh_Slow",
            Self::NoPlayerConnectionsInRange { .. } => "Rust.Ai.Gen2.SwimmingNPCFSM+Trans_NoPlayerConnectionsInRange",
            Self::RecentlyHurt { .. } => "Rust.Ai.Gen2.SeaTurtleFSM+Trans_RecentlyHurt",
            Self::LoudNoiseNearby => "Rust.Ai.Gen2.SeaTurtleFSM+Trans_LoudNoiseNearby",
        }
    }
}

/// `new Trans_TargetInRange { Range = r }`.
/// `FSMStateBase.Name` of public state `field` of an FSM whose public fields are `states`
/// (field, class): its serialized `_Name` from `names`, else the class default.
pub fn field_state_name(names: &std::collections::HashMap<String, String>, states: &[(&str, &str)], field: &str) -> String {
    if let Some(n) = names.get(field).filter(|n| !n.is_empty()) {
        return n.clone();
    }
    let class = states.iter().find(|s| s.0 == field).map_or(field, |s| s.1);
    default_state_name(class)
}

pub fn in_range(range: f32) -> Leaf {
    Leaf::TargetInRange { range, predict: 0.0 }
}

/// `Trans_IsHealthBelowPercentage.percentage`'s default.
pub const HEALTH_BELOW_DEFAULT: f32 = 0.25;

/// Graph-building shorthands: one call per vanilla `new`, so shared instances stay one `TransId`.
pub(crate) struct B<'a, H: Host<State = Kind, Leaf = Leaf>>(pub &'a mut Fsm<H>);

impl<H: Host<State = Kind, Leaf = Leaf>> B<'_, H> {
    /// A state whose `Name` is the class default (`class` = vanilla's class name).
    pub fn default_named(&mut self, class: &str, k: Kind) -> StateId {
        self.0.state(&default_state_name(class), k)
    }
    pub fn named(&mut self, name: &str, k: Kind) -> StateId {
        self.0.state(name, k)
    }
    pub fn leaf(&mut self, l: Leaf) -> TransId {
        self.0.guard(TransKind::Leaf(l))
    }
    /// `~new Trans_X()` (or `Inverted = true`).
    pub fn not_leaf(&mut self, l: Leaf) -> TransId {
        let t = self.leaf(l);
        self.0.not(t)
    }
    /// An `FSMSlowTransitionBase` leaf.
    pub fn slow(&mut self, l: Leaf) -> TransId {
        self.0.guard(TransKind::Slow { leaf: l, cached: false, last: None })
    }
    pub fn not(&mut self, t: TransId) -> TransId {
        self.0.not(t)
    }
    /// `a & b & c …`: left-nested binary `Trans_And`s, as the operator builds them.
    pub fn and(&mut self, parts: &[TransId]) -> TransId {
        parts[1..].iter().fold(parts[0], |acc, &p| self.0.and(&[acc, p]))
    }
    pub fn or(&mut self, parts: &[TransId]) -> TransId {
        parts[1..].iter().fold(parts[0], |acc, &p| self.0.or(&[acc, p]))
    }
    /// `new Trans_And { a, b, … }`: one composite of every part.
    pub fn and_all(&mut self, parts: &[TransId]) -> TransId {
        self.0.and(parts)
    }
    pub fn cooldown(&mut self, s: f32) -> TransId {
        self.0.guard(TransKind::Cooldown { cooldown: s, only_when_started: false, last: None })
    }
    pub fn elapsed(&mut self, d: f64) -> TransId {
        self.0.guard(TransKind::ElapsedTime { duration: d, start: 0.0 })
    }
    pub fn elapsed_rand(&mut self, min: f64, max: f64) -> TransId {
        self.0.guard(TransKind::ElapsedTimeRandomized { min, max, duration: 0.0, start: 0.0 })
    }
    pub fn chance(&mut self, c: f32) -> TransId {
        self.0.guard(TransKind::RandomChance { chance: c, triggered: false })
    }
    pub fn triggerable(&mut self) -> TransId {
        self.0.guard(TransKind::Triggerable { triggered: false, param: None })
    }
    pub fn always(&mut self) -> TransId {
        self.0.guard(TransKind::AlwaysValid)
    }
    pub fn dead(&mut self) -> TransId {
        self.0.guard(TransKind::Dead)
    }
    pub fn tick(&mut self, from: StateId, to: StateId, t: TransId) {
        self.0.tick_to(from, to, t);
    }
    pub fn end(&mut self, from: StateId, to: StateId, t: Option<TransId>) {
        self.0.end_to(from, to, t);
    }
    pub fn fail(&mut self, from: StateId, to: StateId, t: Option<TransId>) {
        self.0.fail_to(from, to, t);
    }
    pub fn kids(&mut self, parent: StateId, kids: &[StateId]) {
        self.0.children(parent, kids);
    }
    /// `RegisterDebugMoveTo(attach)`.
    pub fn debug_move_to(&mut self, attach: StateId) -> DebugMove {
        let s = self.0.state("DebugMoveTo", Kind::DebugMoveTo);
        self.0.register_debug_move_to(attach, s)
    }
}

/// `SetState(initial)` + `SetFsmActive(true)`, the end of every `InitShared` here.
pub fn start<H: Host<State = Kind, Leaf = Leaf>>(f: &mut Fsm<H>, host: &mut H, initial: StateId) {
    f.set_state(host, initial, H::Payload::default(), None);
    f.set_active(true);
}
