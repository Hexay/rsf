//! The livestock graph's state and guard kinds ([`super::graph::build`]); the host runs their
//! bodies ([`super::states`], [`super::motion`], [`super::consume`], the generic states) and
//! answers the guards ([`super::trans`], [`super::routine`], `fsm::guards`).

use super::consume::ConsumeSearch;
use super::routine::{AfterFailedFoodSearch, WantsBedtimeRest, WantsRest, WantsSleep};
use super::trans::Sort;

/// One per `LivestockAnimalFSM` state field (containers are `Nothing`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Nothing,
    RandomIdle,
    Roam,
    FriskyCanter,
    Follow,
    TurnToLeader,
    CuriousFollow,
    Patrol,
    Graze,
    Drink,
    Flee,
    Sleep,
    Rest,
    FoodSearch,
    SeekMate,
    AwaitMate,
    Frolic,
    Mate,
    Pregnant,
    Newborn,
    StayNearMother,
    Hurt,
    TurnAndRun,
    GetUp,
    RaiseHead,
    WarnApproach,
    Warn,
    ChargeRun,
    Headbutt,
    Kick,
    KickBehind,
    TurnToFace,
    TurnCantering,
    Observe,
    ReturnToHerd,
    Dead,
    DebugMoveTo,
    MountVehicle,
    Mounted,
    DismountVehicle,
}

/// The state fields in declaration order: kind, the class's default name, the field. A prefab
/// serializes its own `_Name` per field ([`super::graph::name_states`]).
pub(super) const STATES: [(Kind, &str, &str); 39] = [
    (Kind::RandomIdle, "PlayRandomAnimation", "randomIdle"),
    (Kind::Roam, "LivestockRoam", "roam"),
    (Kind::FriskyCanter, "FriskyCanter", "friskyCanter"),
    (Kind::Follow, "Follow", "follow"),
    (Kind::TurnToLeader, "TurnToLeader", "turnToLeader"),
    (Kind::CuriousFollow, "CuriousFollow", "curiousFollow"),
    (Kind::Patrol, "Patrol_Points", "patrol"),
    (Kind::Graze, "Graze", "graze"),
    (Kind::Drink, "Drink", "drink"),
    (Kind::Flee, "HerdFlee", "flee"),
    (Kind::Sleep, "Sleep", "sleep"),
    (Kind::Rest, "Rest", "rest"),
    (Kind::FoodSearch, "PlayAnimation", "foodSearch"),
    (Kind::SeekMate, "SeekMate", "seekMate"),
    (Kind::AwaitMate, "AwaitMate", "awaitMate"),
    (Kind::Frolic, "Frolic", "frolic"),
    (Kind::Mate, "Mate", "mate"),
    (Kind::Pregnant, "Pregnant", "pregnant"),
    (Kind::Newborn, "Newborn", "newborn"),
    (Kind::StayNearMother, "StayNearMother", "stayNearMother"),
    (Kind::Hurt, "LivestockHurt", "hurt"),
    (Kind::TurnAndRun, "TurnAndRun", "turnAndRun"),
    (Kind::GetUp, "GetUp", "getUp"),
    (Kind::RaiseHead, "RaiseHead", "raiseHead"),
    (Kind::WarnApproach, "SquareUpApproach", "warnApproach"),
    (Kind::Warn, "Stomp", "warn"),
    (Kind::ChargeRun, "MoveToTarget", "chargeRun"),
    (Kind::Headbutt, "AttackWithTracking", "headbutt"),
    (Kind::Kick, "ShovingAttack", "kick"),
    (Kind::KickBehind, "ShovingAttack", "kickBehind"),
    (Kind::TurnToFace, "TurnToTarget", "turnToFace"),
    (Kind::TurnCantering, "TurnToTarget", "turnCantering"),
    (Kind::Observe, "HoldGround", "observe"),
    (Kind::ReturnToHerd, "ReturnToHerd", "returnToHerd"),
    (Kind::Dead, "Dead", "dead"),
    (Kind::MountVehicle, "MountVehicle", "mountVehicle"),
    (Kind::Mounted, "Mounted", "mounted"),
    (Kind::DismountVehicle, "DismountVehicle", "dismountVehicle"),
    (Kind::DebugMoveTo, "DebugMoveTo", "debugMoveTo"),
];

/// The component's serialized `*Transition` fields the prefabs set apart from the classes' defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionFields {
    /// `grazeTransition.searchRadius`
    pub graze_search_radius: f32,
    /// `strayedFromMotherTransition.strayDistance`
    pub mother_stray_distance: f32,
}

impl Default for TransitionFields {
    fn default() -> Self {
        Self { graze_search_radius: 10.0, mother_stray_distance: 15.0 }
    }
}

/// The world-reading guards, with their fields. Slow ones are wrapped in `TransKind::Slow`.
#[derive(Debug, Clone, PartialEq)]
pub enum Leaf {
    IsNavmeshReady,
    HasTarget,
    TargetIsInSafeZone,
    IsInSafeZone,
    IsInWater { min_depth: f32 },
    IsTargetInWater,
    TargetInRange { range: f32, time_to_predict: f32, max_height_difference: f32 },
    TargetEntersRange { range: f32, was_in_range: bool },
    TargetInFront { angle: f32 },
    CanReachTarget,
    HasStraightPathToTarget { project_target: bool },
    IsFollowingPlayer,
    LeaderBehind,
    Stranded,
    IsCuriousAboutPlayer,
    HasKick,
    HasCanterTurn,
    StillCuriousAboutPlayer,
    RecentlyHurt { threshold: f32 },
    LoudNoiseNearby { range: f32 },
    ChasedFromBehind { range: f32, rear_angle: f32 },
    AggressorNearby,
    /// `Trans_IsGrazeLocationInRange` / `Trans_IsDrinkSourceInRange`.
    ConsumeLocationInRange(ConsumeSearch),
    CanBreed { retry_delay: f32 },
    HasMateRequest,
    SuitorIsFrolicking,
    IsMale,
    IsCourting,
    IsPregnant,
    IsNewborn,
    IsVeryHappy { chance: f32 },
    StrayedFromHerd { stray_distance: f32 },
    StrayedFromMother { stray_distance: f32 },
    WantsBedtimeRest(WantsBedtimeRest),
    /// `Trans_FoodSearchFailed` / `Trans_LooksElsewhereForFood`.
    AfterFailedFoodSearch(AfterFailedFoodSearch),
    WantsRest(WantsRest),
    WantsSleep(WantsSleep),
    HerdMateHurt,
    WouldRunFromAHit { bull_stands_ground_above: f32 },
    TargetNearHerd { threat_distance: f32 },
    LeadOutranksTarget,
    /// `Trans_HasThreatTarget`, or `Trans_IsProtective` (`sort`).
    HasThreatTarget { target_protected_by_mount: bool, sort: Sort },
    IsLyingDown,
}

impl Leaf {
    /// The class declaring its `EvaluateInternal` (`Host::leaf_class`).
    pub fn class(&self) -> &'static str {
        match self {
            Self::IsNavmeshReady => "Rust.Ai.Gen2.Trans_IsNavmeshReady",
            Self::HasTarget => "Rust.Ai.Gen2.Trans_HasTarget",
            Self::TargetIsInSafeZone => "Rust.Ai.Gen2.Trans_TargetIsInSafeZone",
            Self::IsInSafeZone => "Rust.Ai.Gen2.Trans_IsInSafeZone",
            Self::IsInWater { .. } => "Rust.Ai.Gen2.Trans_IsInWater_Slow",
            Self::IsTargetInWater => "Rust.Ai.Gen2.Trans_IsTargetInWater",
            Self::TargetInRange { .. } => "Rust.Ai.Gen2.Trans_TargetInRange",
            Self::TargetEntersRange { .. } => "Rust.Ai.Gen2.Trans_TargetEntersRange",
            Self::TargetInFront { .. } => "Rust.Ai.Gen2.Trans_TargetInFront",
            Self::CanReachTarget => "Rust.Ai.Gen2.Trans_CanReachTarget_Slow",
            Self::HasStraightPathToTarget { .. } => "Rust.Ai.Gen2.Trans_HasStraightPathToTarget",
            Self::IsFollowingPlayer => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsFollowingPlayer",
            Self::LeaderBehind => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_LeaderBehind",
            Self::Stranded => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_Stranded",
            Self::IsCuriousAboutPlayer => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsCuriousAboutPlayer",
            Self::HasKick => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HasKick",
            Self::HasCanterTurn => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HasCanterTurn",
            Self::StillCuriousAboutPlayer => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_StillCuriousAboutPlayer",
            Self::RecentlyHurt { .. } => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_RecentlyHurt",
            Self::LoudNoiseNearby { .. } => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_LoudNoiseNearby",
            Self::ChasedFromBehind { .. } => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_ChasedFromBehind",
            Self::AggressorNearby => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_AggressorNearby",
            Self::ConsumeLocationInRange(_) => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsConsumeLocationInRange",
            Self::CanBreed { .. } => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_CanBreed",
            Self::HasMateRequest => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HasMateRequest",
            Self::SuitorIsFrolicking => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_SuitorIsFrolicking",
            Self::IsMale => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsMale",
            Self::IsCourting => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsCourting",
            Self::IsPregnant => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsPregnant",
            Self::IsNewborn => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsNewborn",
            Self::IsVeryHappy { .. } => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsVeryHappy",
            Self::StrayedFromHerd { .. } => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_StrayedFromHerd",
            Self::StrayedFromMother { .. } => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_StrayedFromMother",
            Self::WantsBedtimeRest(_) => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WantsBedtimeRest",
            Self::AfterFailedFoodSearch(_) => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_AfterFailedFoodSearch",
            Self::WantsRest(_) => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WantsRest",
            Self::WantsSleep(_) => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WantsSleep",
            Self::HerdMateHurt => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HerdMateHurt",
            Self::WouldRunFromAHit { .. } => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WouldRunFromAHit",
            Self::TargetNearHerd { .. } => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_TargetNearHerd",
            Self::LeadOutranksTarget => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_LeadOutranksTarget",
            Self::HasThreatTarget { .. } => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_HasThreatTarget",
            Self::IsLyingDown => "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsLyingDown",
        }
    }
}
