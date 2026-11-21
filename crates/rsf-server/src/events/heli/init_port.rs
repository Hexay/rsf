//! PatrolHelicopterAI.InitializeAI. Breadth pass: unwired.

use bevy_ecs::prelude::*;

use super::PatrolHeli;

/// port: PatrolHelicopterAI.InitializeAI — returns `_lastThinkTime`; `timeSinceRestrictedPatrolSize = 0`.
#[crate::probe::hit]
pub fn initialize_ai(world: &World, h: &mut PatrolHeli) -> f32 {
    // TODO(exact): `_lastThinkTime` is `Time.realtimeSinceStartup`, not the sim's `Time.time`
    let last_think_time = crate::determinism::start::time(world);
    h.restricted_since = crate::determinism::start::time(world);
    last_think_time
}
