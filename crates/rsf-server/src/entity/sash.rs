//! `BasePlayer.PlayerFlags.DisplaySash`: set when a hostile weapon enters the player's
//! inventory (`PlayerInventory.OnItemAddedOrRemoved`), cleared by `RespawnAt`; the corpse shows
//! it as `Reserved5`.

use bevy_ecs::prelude::*;

use super::NetworkDirty;
use super::player::Player;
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

/// port: BasePlayer.SetPlayerFlag — `SendNetworkUpdate` only on a change.
#[crate::probe::hit]
pub fn set_player_flag(world: &mut World, e: Entity, flag: i32, on: bool) {
    if let Some(mut p) = world.get_mut::<Player>(e)
        && p.has(flag) != on
    {
        p.set(flag, on);
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// port: PlayerInventory.OnItemAddedOrRemoved (added) — the sash for a hostile item.
#[crate::probe::hit]
pub fn on_item_added(world: &mut World, e: Entity, itemid: i32) {
    let shown = world.get::<Player>(e).is_none_or(|p| p.has(DISPLAY_SASH));
    if !shown && is_hostile_item(world, itemid) {
        set_player_flag(world, e, DISPLAY_SASH, true);
    }
}
