//! Oxide's item hooks: OnItemUse, OnItemAddedToContainer, OnItemRemovedFromContainer
//! (docs/server/PLUGINS-HOOKS.md). Slots (dotnet/RsfHost/ItemHooks.cs): `value` = item uid,
//! `value2` = container uid, `item` = the item as the server has it.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, HookItem, subscribed};

use super::hooks::{call, call_full};
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;
use crate::loot::LootInventory;

fn hook_item(i: &Item) -> HookItem {
    HookItem { item_id: i.itemid, amount: i.amount, skin: i.skin }
}

/// OnItemUse(item, amount) — Item.UseItem once `amount > 0`, on `player`'s item `uid`: an `int`
/// result replaces the amount (Oxide's UseArgumentAndReturn).
pub fn item_use(world: &mut World, player: Entity, uid: u64, n: i32) -> i32 {
    if n <= 0 || !subscribed(Hook::OnItemUse) {
        return n;
    }
    let Some(inv) = world.get::<PlayerInventory>(player) else { return n };
    let Some((c, i)) = inv.containers.find(uid) else { return n };
    let mut item = hook_item(&inv.containers.0[c].items[i]);
    let args = Args { value: uid, ints: [n, 0, 0], item: Some(&mut item), ..Args::default() };
    match call_full(world, Hook::OnItemUse, player, None, args) {
        Some(out) if out.ints[1] == 1 => out.ints[0],
        _ => n,
    }
}

/// OnItemAddedToContainer / OnItemRemovedFromContainer(container, item) at the end of a
/// successful ItemContainer.Insert / Remove, fired in order after the handler
/// (`item::container_log`). The container's owner is a player or a loot inventory; moves in
/// other containers, or ones gone by then, fire nothing.
pub(super) fn fire_container_moves(world: &mut World) {
    for m in crate::item::container_log::take() {
        let Some((owner, which)) = container_owner(world, m.container) else { continue };
        let hook = if m.added { Hook::OnItemAddedToContainer } else { Hook::OnItemRemovedFromContainer };
        let mut item = hook_item(&m.item);
        let args = Args { value: m.item.uid, value2: m.container, ints: [which, 0, 0], item: Some(&mut item), ..Args::default() };
        call(world, hook, owner, None, args);
    }
}

/// The owner and which of its containers: a player's main/belt/wear index, -1 = a loot inventory.
fn container_owner(world: &mut World, uid: u64) -> Option<(Entity, i32)> {
    let mut players = world.query::<(Entity, &PlayerInventory)>();
    let player = players
        .iter(world)
        .find_map(|(e, inv)| inv.containers.0.iter().position(|c| c.uid == uid).map(|i| (e, i as i32)));
    if player.is_some() {
        return player;
    }
    let mut loot = world.query::<(Entity, &LootInventory)>();
    loot.iter(world).find(|(_, l)| l.0.uid == uid).map(|(e, _)| (e, -1))
}
