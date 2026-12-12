//! `SleepingBag` getters, `FindForPlayer` and `OnPlayerDeath` (SleepingBag.cs:499-560) over the live
//! bag state in `base::bag`. Breadth pass: unwired.

use bevy_ecs::prelude::*;

use crate::base::bag::{Bag, Bags, valid_for_player};

/// port: SleepingBag.get_showOnCompass
#[crate::probe::hit]
pub fn show_on_compass(world: &World, bag: Entity) -> bool {
    world.get::<Bag>(bag).is_some_and(|b| b.show_on_compass)
}

/// port: SleepingBag.get_favourite
#[crate::probe::hit]
pub fn favourite(world: &World, bag: Entity) -> bool {
    world.get::<Bag>(bag).is_some_and(|b| b.favourite)
}

/// port: SleepingBag.CanUseNetworkCache — never: the save is per viewer.
#[crate::probe::hit]
pub fn can_use_network_cache() -> bool {
    false
}

/// port: SleepingBag.FindForPlayer(System.UInt64,System.Boolean) — the player's bags (`bagsPerPlayer`
/// order), only the valid ones unless `ignore_timers`.
#[crate::probe::hit]
pub fn find_for_player(world: &World, player_id: u64, ignore_timers: bool) -> Vec<Entity> {
    let Some(list) = world.get_resource::<Bags>().and_then(|b| b.per_player.get(&player_id)) else { return Vec::new() };
    if ignore_timers {
        return list.clone();
    }
    list.iter().copied().filter(|&b| valid_for_player(world, b, player_id, ignore_timers)).collect()
}

/// port: SleepingBag.OnPlayerDeath — the bags whose timers `SetBagTimer(bag, death position,
/// Death, player)` restarts. TODO(exact): `base::bag::Reset` has no Death reason (game-mode bag
/// rules); the caller applies the timer.
#[crate::probe::hit]
pub fn on_player_death(world: &World, player_id: u64) -> Vec<Entity> {
    find_for_player(world, player_id, true)
}
