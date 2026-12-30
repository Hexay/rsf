//! A scientist boat's lights.

use bevy_ecs::prelude::*;

use crate::base::flags::{self, RESERVED5};
use crate::spawn_group::boat::BoatAi;

pub const CHECK: &str = "BoatAI.NightCheck";

/// port: BoatAI.NightCheck — the boat's `Reserved5` between 19 h and 8 h.
/// TODO(exact): SetupInternal's extra `Invoke(NightCheck, 1)` isn't queued.
#[crate::probe::hit]
pub fn night_check(world: &mut World, ai: Entity) {
    let Some(boat) = world.get::<BoatAi>(ai).map(|a| a.boat).filter(|&b| world.get_entity(b).is_ok()) else { return };
    let night = crate::metabolism::tod::late_hour(world).is_some_and(|h| !(8.0..=19.0).contains(&h));
    if crate::deployable::ctx::has(world, boat, RESERVED5) != night {
        flags::set(world, boat, RESERVED5, night);
    }
}
