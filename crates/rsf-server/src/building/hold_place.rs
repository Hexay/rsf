//! Deployables with `Construction.holdToPlaceDuration`: the client reports when the hold begins,
//! `UpdatePlacement` wants the player still there and the hold as long as the duration.

use bevy_ecs::prelude::*;

use crate::deployable::ctx::is;
use crate::determinism::start::time;
use crate::entity::NetIndex;
use crate::entity::bounds::position;

/// `StartDurationPlace`'s RPC id.
pub const START_DURATION_PLACE: u32 = 3_892_284_151;

/// port: Planner.StartDurationPlace — `CallsPerSecond(10)`, `IsActiveItem`; then the owner's position and
/// the time, on this planner.
#[crate::probe::hit]
pub fn start_duration_place(world: &mut World, player: Entity, planner: Entity) {
    if !crate::entity::rpc_server::calls_per_second(world, player, START_DURATION_PLACE, 10) {
        return;
    }
    if !crate::melee::is_active_item(world, player, planner) {
        tracing::debug!(target: "rsf_server::validate", "Planner.StartDurationPlace: IsActiveItem");
        return;
    }
    let Some(at) = crate::entity::held::owner_player(world, planner).and_then(|o| position(world, o)) else { return };
    let now = time(world);
    world.resource_mut::<NetIndex>().1.duration_places.insert(planner, (at, now));
}

/// `UpdatePlacement`'s hold check: the player within 1 m of where the hold began, the hold within 0.5 s of
/// `duration`. A held entity that is no planner passes; a planner never started sits at the origin and time 0.
pub(super) fn held_long_enough(world: &World, player: Entity, duration: f32) -> bool {
    let Some(planner) = crate::entity::player_held::get_held_entity(world, player).filter(|&h| is(world, h, "Planner")) else {
        return true;
    };
    let (from, start) = world.resource::<NetIndex>().1.duration_places.get(&planner).copied().unwrap_or_default();
    let at = position(world, player).unwrap_or_default();
    super::geom::distance(at, from) <= 1.0 && ((time(world) - start) - duration).abs() <= 0.5
}
