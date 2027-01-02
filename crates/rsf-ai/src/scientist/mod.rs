//! `Scientist2FSM`, `_Shotgun` and `_Heavy` (`ScientistNPC2`): the state and guard kinds their graphs
//! use. Like the animals, behaviour that reads the world is the host's ([`patrol::ScientistEnv`]).

pub mod dogfight;
pub mod flank;
pub mod graph;
pub mod grenade;
pub mod hide;
pub mod patrol;
pub mod peek;
pub mod rush;
pub mod search;
pub mod stay;
mod shoot_update;
pub mod shooting;
pub mod surprised;
pub mod target;

use crate::math::V3;

/// A state's behaviour (`State_*`); containers and `WaitForNavMesh` are `Nothing`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Nothing,
    PatrolIdle,
    Patrol,
    /// `State_Search`; `SearchPastLKP` is its clone with `predict`, no `loop`.
    Search { predict: bool, looping: bool },
    /// `State_ScientistRush`.
    Rush,
    /// `State_ScientistDead`.
    Dead,
    DogFight,
    /// `State_MoveToCoverHiddenFromTarget`.
    GoHide,
    /// `State_MoveToPointWithLosOnTarget`.
    PopOut,
    StayInCover,
    /// `State_ScientistSurprised`.
    Surprised,
    Flank,
    ThrowGrenade,
    /// `State_ScriptedNade`.
    ScriptedNade,
}

/// `ENPCVoicelineCategory`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voiceline {
    Surprise = 1,
    Push = 2,
    Flank = 3,
    Hold = 4,
    Lost = 5,
    Search = 6,
    Reload = 7,
    SurprisedHeavy = 10,
}

/// World-reading guards (`Trans_*`); the host answers them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Leaf {
    IsNavmeshReady,
    HasTarget,
    IsReloading,
    CanSeeTarget,
    TargetLkpInRange { range: f32 },
    /// `Trans_TargetLkpInRange` with `Predict`.
    TargetPredictedLkpInRange { range: f32 },
    /// `Trans_IsMuzzleClear_Slow` (slow).
    IsMuzzleClear,
    IsTargetLkpInOurZone,
    TargetSurprised,
    TargetIsLowHealth,
    TargetIsUndergeared,
    IsTargetInWater,
    HasBlackboardBool { key: &'static str },
    TargetLost { min_lost: f32 },
    TargetCamping,
    /// `Trans_CanThrowGrenade` (slow).
    CanThrowGrenade,
    /// `Trans_Bark`: always true; the voiceline plays when taken.
    Bark(Voiceline),
    TargetInRange { range: f32 },
    IsTargetRunning,
    /// `previousLkp`, set on state enter and on every non-flanked evaluation.
    IsFlankedByTarget { previous: Option<V3> },
    HeardNoise,
}

impl Leaf {
    /// Vanilla's transition class (`Host::leaf_class`).
    pub fn class(&self) -> &'static str {
        match self {
            Self::IsNavmeshReady => "Rust.Ai.Gen2.Trans_IsNavmeshReady",
            Self::HasTarget => "Rust.Ai.Gen2.Trans_HasTarget",
            Self::IsReloading => "Rust.Ai.Gen2.Trans_IsReloading",
            Self::CanSeeTarget => "Rust.Ai.Gen2.Trans_CanSeeTarget",
            Self::TargetLkpInRange { .. } | Self::TargetPredictedLkpInRange { .. } => "Rust.Ai.Gen2.Trans_TargetLkpInRange",
            Self::IsMuzzleClear => "Rust.Ai.Gen2.Trans_IsMuzzleClear_Slow",
            Self::IsTargetLkpInOurZone => "Rust.Ai.Gen2.Trans_IsTargetLkpInOurZone",
            Self::TargetSurprised => "Rust.Ai.Gen2.Trans_TargetSurprised",
            Self::TargetIsLowHealth => "Rust.Ai.Gen2.Trans_TargetIsLowHealth",
            Self::TargetIsUndergeared => "Rust.Ai.Gen2.Trans_TargetIsUndergeared",
            Self::IsTargetInWater => "Rust.Ai.Gen2.Trans_IsTargetInWater",
            Self::HasBlackboardBool { .. } => "Rust.Ai.Gen2.Trans_HasBlackboardBool",
            Self::TargetLost { .. } => "Rust.Ai.Gen2.Trans_TargetLost",
            Self::TargetCamping => "Rust.Ai.Gen2.Trans_TargetCamping",
            Self::CanThrowGrenade => "Rust.Ai.Gen2.Trans_CanThrowGrenade",
            Self::Bark(_) => "Rust.Ai.Gen2.Trans_Bark",
            Self::TargetInRange { .. } => "Rust.Ai.Gen2.Trans_TargetInRange",
            Self::IsTargetRunning => "Rust.Ai.Gen2.Trans_IsTargetRunning",
            Self::IsFlankedByTarget { .. } => "Rust.Ai.Gen2.Trans_IsFlankedByTarget",
            Self::HeardNoise => "Rust.Ai.Gen2.Trans_HeardNoise",
        }
    }
}
