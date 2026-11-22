//! `BuildingGradeDecay` / `BuildingBlockDecay` overrides as standalone fns (BuildingGradeDecay.cs,
//! BuildingBlockDecay.cs). Breadth pass: unwired; `privilege::decay` holds the live dispatch.

use super::convars::UpkeepConvars;
use super::defs::{grade_delay, grade_duration};
use crate::building::defs::grade;

/// port: BuildingGradeDecay.GetDecayDelay — of `decayGrade`.
#[crate::probe::hit]
pub fn grade_decay_delay(cv: &UpkeepConvars, decay_grade: i32) -> f32 {
    grade_delay(cv, decay_grade)
}

/// port: BuildingGradeDecay.GetDecayDuration
#[crate::probe::hit]
pub fn grade_decay_duration(cv: &UpkeepConvars, decay_grade: i32) -> f32 {
    grade_duration(cv, decay_grade)
}

/// port: BuildingGradeDecay.ShouldDecay — `entity.IsOutside()` passed in.
#[crate::probe::hit]
pub fn grade_should_decay(cv: &UpkeepConvars, is_outside: impl FnOnce() -> bool) -> bool {
    if cv.upkeep {
        return true;
    }
    is_outside()
}

/// port: BuildingBlockDecay.GetDecayDelay — the block's grade, `Twigs` for a non-block.
#[crate::probe::hit]
pub fn block_decay_delay(cv: &UpkeepConvars, block_grade: Option<i32>) -> f32 {
    grade_delay(cv, block_grade.unwrap_or(grade::TWIGS))
}

/// port: BuildingBlockDecay.GetDecayDuration
#[crate::probe::hit]
pub fn block_decay_duration(cv: &UpkeepConvars, block_grade: Option<i32>) -> f32 {
    grade_duration(cv, block_grade.unwrap_or(grade::TWIGS))
}

/// port: BuildingBlockDecay.ShouldDecay — `restricted_group` = `net.group.restricted`.
#[crate::probe::hit]
pub fn block_should_decay(cv: &UpkeepConvars, restricted_group: bool, is_foundation: bool, block_grade: Option<i32>) -> bool {
    if restricted_group {
        return false;
    }
    if cv.upkeep {
        return true;
    }
    if is_foundation {
        return true;
    }
    block_grade.is_none_or(|g| g == grade::TWIGS)
}

/// port: BuildingBlockDecay.AttributeSetup — `isFoundation` from the prefab name.
#[crate::probe::hit]
pub fn block_is_foundation(name: &str) -> bool {
    name.contains("foundation") || name.contains("hull")
}
