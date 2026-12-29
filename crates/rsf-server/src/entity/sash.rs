//! `BasePlayer.PlayerFlags.DisplaySash`: set when a hostile weapon enters the player's
//! inventory (`PlayerInventory.OnItemAddedOrRemoved`), cleared by `RespawnAt`; the corpse shows
//! it as `Reserved5`.

use bevy_ecs::prelude::*;

use super::NetworkDirty;
use crate::truth::{ItemDefinitions, Prefabs};

/// `BasePlayer.PlayerFlags.DisplaySash`.
pub const DISPLAY_SASH: i32 = 0x8000;

/// port: BasePlayer.IsHostileItem — a holdable item whose held entity is an `AttackEntity` with
/// `hostile` (`hostileScore > 0`).
#[crate::probe::hit]
pub fn is_hostile_item(world: &World, itemid: i32) -> bool {
    let Some(prefab) = world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.held_entity) else {
        return false;
    };
    world
        .resource::<Prefabs>()
        .get(prefab)
        .is_some_and(|p| p.is("AttackEntity") && p.hostile_score > 0.0)
}

/// port: BasePlayer.SetPlayerFlag — `SendNetworkUpdate` only on a change; player-type NPCs too
/// (`player_flags::put`).
#[crate::probe::hit]
pub fn set_player_flag(world: &mut World, e: Entity, flag: i32, on: bool) {
    use super::player_flags::{get, has_flags, put};
    let Some(flags) = get(world, e) else { return };
    if has_flags(flags, flag) == on {
        return;
    }
    if put(world, e, if on { flags | flag } else { flags & !flag }) {
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// port: PlayerInventory.OnItemAddedOrRemoved (added) — the sash for a hostile item.
#[crate::probe::hit]
pub fn on_item_added(world: &mut World, e: Entity, itemid: i32) {
    let shown = super::player_flags::get(world, e).is_none_or(|f| f & DISPLAY_SASH != 0);
    if !shown && is_hostile_item(world, itemid) {
        set_player_flag(world, e, DISPLAY_SASH, true);
    }
}

/// [`on_item_added`] inside an NPC's ServerInit: before `isSpawned`, `SendNetworkUpdate` does nothing.
pub fn on_loadout_item(world: &mut World, e: Entity, itemid: i32) {
    if is_hostile_item(world, itemid)
        && let Some(flags) = super::player_flags::get(world, e)
    {
        super::player_flags::put(world, e, flags | DISPLAY_SASH);
    }
}
