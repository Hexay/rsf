//! Animal FSMs (`Rust.Ai.Gen2`): the state and transition kinds the graphs use. Behaviour of the
//! states and the world-reading guards is the host's (senses, navmesh, montages).

pub mod base_npc2;
pub mod basic;
pub mod basic_hooks;
pub mod bodies;
pub mod chase;
pub mod chicken;
pub mod critter;
pub mod critter_fsm;
pub mod critter_states;
pub mod critter_sync;
pub mod dead;
pub mod env;
pub mod eqs;
pub mod shark;
mod shark_env;
pub mod shark_motion;
mod shark_states;
pub mod states;
pub mod sea_states;
pub mod swimming_fsm;
pub mod syncvars;
pub mod water;

/// A state's behaviour (`State_*`); containers and `WaitForNavmesh`/`Cooldown` are `Nothing`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Nothing,
    Roam,
    Idle,
    Sleep,
    Chase,
    Attack,
    Flee,
    Dead,
    /// `CritterAnimalFSM.State_Deactivate`.
    Deactivate,
    /// `State_PlayRandomAnimation` (the critters' idle).
    RandomIdle,
    /// `CritterAnimalFSM.State_Idle` (FrogFSM's idle).
    StopIdle,
    /// `CritterAnimalFSM.State_Interested`.
    Interested,
    /// The critters' second `State_Flee` (`startle`).
    Startle,
}

/// World-reading guards (`Trans_*`); the host answers them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Leaf {
    IsNavmeshReady,
    IsAfraidOfTarget,
    HasTarget,
    /// `Trans_IsInWater_Slow`.
    IsInWater { min_depth: f32 },
    IsTargetInWater,
    IsHealthBelow { fraction: f32 },
    TargetIsInSafeZone,
    TargetInRange { range: f32, offset: [f32; 3] },
    HasStraightPathToTarget,
    /// `Trans_CanReachTarget_Slow`.
    CanReachTarget,
    /// `CritterAnimalFSM.Trans_NoPlayerConnectionsInRange` (its 5 s cache).
    NoPlayerConnectionsInRange(critter_fsm::NoPlayerConnections),
    /// `CritterAnimalFSM.Trans_RecentlyHurt`.
    RecentlyHurt { threshold: f32 },
    /// `CritterAnimalFSM.Trans_LoudNoiseNearby`.
    LoudNoiseNearby,
    /// `CritterAnimalFSM.Trans_IsInterestingLocationInRange`.
    IsInterestingLocationInRange { search_radius: f32, topology: i32, timeout: f32 },
}

impl Leaf {
    /// `new Trans_NoPlayerConnectionsInRange()` (critter: 5 s); `Init` is [`critter_fsm::init_no_players`].
    pub fn no_players() -> Self {
        Self::NoPlayerConnectionsInRange(critter_fsm::NoPlayerConnections::new(5.0))
    }

    /// Vanilla's transition class (`Host::leaf_class`).
    pub fn class(&self) -> &'static str {
        match self {
            Self::IsNavmeshReady => "Rust.Ai.Gen2.Trans_IsNavmeshReady",
            Self::IsAfraidOfTarget => "Rust.Ai.Gen2.Trans_IsAfraidOfTarget",
            Self::HasTarget => "Rust.Ai.Gen2.Trans_HasTarget",
            Self::IsInWater { .. } => "Rust.Ai.Gen2.Trans_IsInWater_Slow",
            Self::IsTargetInWater => "Rust.Ai.Gen2.Trans_IsTargetInWater",
            Self::IsHealthBelow { .. } => "Rust.Ai.Gen2.Trans_IsHealthBelowPercentage",
            Self::TargetIsInSafeZone => "Rust.Ai.Gen2.Trans_TargetIsInSafeZone",
            Self::TargetInRange { .. } => "Rust.Ai.Gen2.Trans_TargetInRange",
            Self::HasStraightPathToTarget => "Rust.Ai.Gen2.Trans_HasStraightPathToTarget",
            Self::CanReachTarget => "Rust.Ai.Gen2.Trans_CanReachTarget_Slow",
            Self::NoPlayerConnectionsInRange { .. } => "Rust.Ai.Gen2.CritterAnimalFSM+Trans_NoPlayerConnectionsInRange",
            Self::RecentlyHurt { .. } => "Rust.Ai.Gen2.CritterAnimalFSM+Trans_RecentlyHurt",
            Self::LoudNoiseNearby => "Rust.Ai.Gen2.CritterAnimalFSM+Trans_LoudNoiseNearby",
            Self::IsInterestingLocationInRange { .. } => "Rust.Ai.Gen2.CritterAnimalFSM+Trans_IsInterestingLocationInRange",
        }
    }
}
