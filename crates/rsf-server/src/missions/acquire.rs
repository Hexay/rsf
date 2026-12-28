//! `MissionEventType.ACQUIRE_ITEM` from the player containers' inserts (`item::container_log`).

use bevy_ecs::prelude::*;

use super::pm;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;

/// port: PlayerInventory.OnItemAddedOrRemoved's mission event — in insert order, for main, belt and wear.
/// Vanilla raises it inside the insert. Gives, pickups, crafts and what is taken from loot call this right after
/// theirs; TODO(exact): other inserts (a move within the inventory, lockers, racks) wait for the message's or frame's end.
#[crate::probe::hit]
pub fn on_items_added(world: &mut World) {
    let added = crate::item::container_log::take_added();
    if added.is_empty() || !pm::enabled(world) {
        return;
    }
    let mut q = world.query::<(Entity, &Player, &PlayerInventory)>();
    let listening = q.iter(world).filter(|(_, p, _)| p.missions.active_index != -1);
    let owners: Vec<(Entity, u64)> = listening.flat_map(|(e, _, inv)| inv.containers.0.iter().map(move |c| (e, c.uid))).collect();
    if owners.is_empty() {
        return;
    }
    for a in added {
        if let Some(&(player, _)) = owners.iter().find(|o| o.1 == a.container) {
            pm::process_mission_event_int(world, player, pm::event::ACQUIRE_ITEM, a.itemid, a.amount as f32); // as-ok: C# (float)int
        }
    }
}
