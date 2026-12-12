//! PatrolHelicopterAI.InitializeAI (Awake's, `heli::awake`).

use bevy_ecs::prelude::*;

use super::PatrolHeli;

/// port: PatrolHelicopterAI.InitializeAI — `_lastThinkTime` = realtimeSinceStartup,
/// `timeSinceRestrictedPatrolSize = 0` (a `Time.time` stamp here).
#[crate::probe::hit]
pub fn initialize_ai(world: &World, h: &mut PatrolHeli) {
    h.last_think_time = super::realtime(world);
    h.restricted_since = crate::determinism::start::time(world);
}
