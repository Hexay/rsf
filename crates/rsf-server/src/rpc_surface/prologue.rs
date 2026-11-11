//! The early returns of unported handlers whose reads may be skipped (surface.json `guarded`):
//! with one ported here, `dispatch::unported` knows whether the reads run. Without one the
//! guarded reads are not replayed, so no kick (most such returns are state checks: not mounted,
//! not admin, can't interact).

use bevy_ecs::prelude::*;

use crate::entity::player::Player;

/// `true` when the handler goes on to its reads.
pub type Proceeds = fn(&World, Entity, Entity) -> bool;

pub fn of(key: &str) -> Option<Proceeds> {
    Some(match key {
        "PlayerInventory.UpdateAccessoryOnItem" => not_wounded,
        _ => return None,
    })
}

/// port: PlayerInventory.UpdateAccessoryOnItem's `msg.player.IsWounded() ||
/// baseEntity.IsTransferring()` return (no transfers here).
#[crate::probe::hit]
fn not_wounded(world: &World, player: Entity, _target: Entity) -> bool {
    !world.get::<Player>(player).is_some_and(|p| p.has(crate::combat::wounded::WOUNDED))
}
