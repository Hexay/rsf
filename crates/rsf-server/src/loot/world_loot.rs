//! Looting an item that lies in the world (a dropped backpack).

use bevy_ecs::prelude::*;

use super::panel::{Looting, RPC_OPEN_LOOT, clear, open_panel, send_update, set_open, start_looting};
use super::pickup::can_interact;
use super::player_loot::{LootRef, add_container};
use super::{nested, source};
use crate::combat::drop_loot::blocked_by_mountable;
use crate::entity::contents_dirty;
use crate::entity::world_item::{WorldItem, on_item_dirty};
use crate::rpc_surface::{Guard, guards::test};
use crate::truth::ItemDefinitions;

const PANEL: &str = "generic_resizable";

/// port: WorldItem.RPC_OpenLoot (guard IsVisible(3)) — `canLootInWorld` contents, `CanInteract`,
/// not blocked by the looter's mount, then `StartLootingEntity`, Open (nothing clears it again:
/// a WorldItem has no `PlayerStoppedLooting`), the panel. `false`: not a world item.
#[crate::probe::hit]
pub fn rpc_open_loot(world: &mut World, player: Entity, target: Entity) -> bool {
    let Some(WorldItem(item, ..)) = world.get::<WorldItem>(target) else { return false };
    let def = world.resource::<ItemDefinitions>().get(item.itemid);
    let lootable = item.contents.is_some() && def.and_then(|d| d.container.as_ref()).is_some_and(|c| c.can_loot_in_world);
    if !test(world, player, target, RPC_OPEN_LOOT, Guard::IsVisible(3.0))
        || !lootable
        || !can_interact(world, player)
        || blocked_by_mountable(world, player)
    {
        tracing::debug!(target: "rsf_server::validate", "WorldItem.RPC_OpenLoot refused");
        return true;
    }
    clear(world, player);
    let looted = world.query::<&Looting>().iter(world).any(|l| l.source == Some(target));
    if !looted {
        settle(world, target);
    }
    start_looting(world, player, target);
    set_open(world, target, true);
    add_container(world, player, LootRef::World(target));
    send_update(world, player);
    open_panel(world, player, PANEL);
    true
}

/// PlayerLoot.Clear's `PlayerStoppedLooting` on a world item: nothing. A change of this frame still
/// marks the item, and stays `dirty` for whoever else loots it. `false`: not a world item.
pub(super) fn closed(world: &mut World, source: Entity) -> bool {
    let Some(w) = world.get::<WorldItem>(source) else { return false };
    if w.0.contents.as_deref().is_some_and(contents_dirty::deep) {
        on_item_dirty(world, source);
    }
    true
}

/// Drops the `dirty` marks from before the looting: whoever set them has sent the item.
fn settle(world: &mut World, target: Entity) {
    if source::get(world, None, target).is_some_and(|c| c.dirty || c.unsent)
        && let Some(mut c) = source::get_mut(world, None, target)
    {
        nested::take_dirty(c.bypass_change_detection());
    }
}
