//! Moving ammo between the owner's inventory and the magazine: `TryReload(Magazine)`,
//! `SwitchAmmoTypesIfNeeded`, `SwitchAmmoTo` and `UnloadAmmo`.

use bevy_ecs::prelude::*;

use super::ammo::{self, find_ammo, find_items_by_itemid, give_to_inventory, give_to_player};
use super::magazine::{Magazine, ammo_def, modify_ammo_count, set_ammo_count, weapon_fields};
use super::reload::has_reload_cooldown;
use super::snowball_gun;
use crate::entity::held::owner_player;
use crate::entity::inventory;
use crate::entity::network::send_network_update_immediate;

/// port: BaseProjectile.TryReloadMagazine — `TryReload`, then `SendNetworkUpdateImmediate`, the
/// removals and `inventory.ServerUpdate(0)`; the shield back up unless a fractional reload goes on.
#[crate::probe::hit]
pub fn try_reload_magazine(world: &mut World, player: Entity, w: Entity, desired: i32) -> bool {
    if snowball_gun::is_snowball_gun(world, w) {
        return snowball_gun::try_reload_magazine(world, player, w);
    }
    let owner = owner_player(world, w).unwrap_or(player);
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnMagazineReload, w, owner) {
        return false;
    }
    if !try_reload(world, player, w, desired, true) {
        return false;
    }
    send_network_update_immediate(world, w);
    crate::item::removes::do_removes(world);
    if let Some(owner) = owner_player(world, w) {
        inventory::server_update(world, owner);
    }
    let fractional = weapon_fields(world, w).is_some_and(|f| f.fractional_reload);
    let loaded = world.get::<Magazine>(w).is_none_or(|m| m.contents == m.capacity || !ammo::has_ammo(world, player, m.ammo_types));
    if !fractional || loaded {
        crate::entity::holster::update_shield_state(world, w, true);
    }
    true
}

/// The magazine emptied before a type change, its contents back to the inventory (no toast) if `refund`.
fn empty_and_switch(world: &mut World, player: Entity, w: Entity, m: Magazine, to: i32, refund: bool) {
    if m.contents > 0 {
        if refund {
            give_to_inventory(world, player, m.ammo_type, m.contents);
        }
        set_ammo_count(world, w, 0);
    }
    if let Some(mut mag) = world.get_mut::<Magazine>(w) {
        mag.ammo_type = to;
    }
}

/// port: BaseProjectile.TryReload — the magazine's ammo type, else (ammo switching allowed) the
/// first ammo of its types with the current contents refunded (or lost); then up to `desired` (−1: fill).
#[crate::probe::hit]
pub(super) fn try_reload(world: &mut World, player: Entity, w: Entity, desired: i32, can_refund_ammo: bool) -> bool {
    let Some(m) = world.get::<Magazine>(w).copied() else {
        return false;
    };
    let switching = weapon_fields(world, w).is_some_and(|f| f.magazine.allow_ammo_switching);
    let mut stacks = find_items_by_itemid(world, player, m.ammo_type);
    if stacks.is_empty() {
        if !switching {
            return false;
        }
        let Some(other) = find_ammo(world, player, m.ammo_types) else {
            return false;
        };
        stacks = find_items_by_itemid(world, player, other);
        if stacks.is_empty() {
            return false;
        }
        empty_and_switch(world, player, w, m, other, can_refund_ammo);
    }
    let m = world.get::<Magazine>(w).copied().unwrap_or(m);
    let mut need = if desired == -1 {
        m.capacity - m.contents
    } else {
        desired
    };
    for uid in stacks {
        let n = need.min(ammo::amount_of(world, player, uid));
        ammo::use_item(world, player, uid, n);
        modify_ammo_count(world, w, n);
        need -= n;
        if need <= 0 {
            break;
        }
    }
    true
}

/// port: BaseProjectile.SwitchAmmoTypesIfNeeded (`CanRefundAmmo`)
#[crate::probe::hit]
pub fn switch_ammo_types_if_needed(world: &mut World, player: Entity, w: Entity) {
    let Some(m) = world.get::<Magazine>(w).copied() else {
        return;
    };
    if !find_items_by_itemid(world, player, m.ammo_type).is_empty() {
        return;
    }
    if let Some(other) = find_ammo(world, player, m.ammo_types) {
        empty_and_switch(world, player, w, m, other, true);
    }
}

/// port: BaseProjectile.SwitchAmmoTo (guard `IsActiveItem`) — an ammo of the magazine's types:
/// the contents back to the player (`note.inv`), the new type, an immediate update.
#[crate::probe::hit]
pub fn switch_ammo_to(world: &mut World, player: Entity, w: Entity, itemid: i32) {
    let Some(m) = world.get::<Magazine>(w).copied() else {
        return;
    };
    if owner_player(world, w).is_none() || itemid == m.ammo_type {
        return;
    }
    if !ammo_def(world, itemid).is_some_and(|a| a.is_ammo(m.ammo_types)) {
        return;
    }
    if m.contents > 0 {
        give_to_player(world, player, m.ammo_type, m.contents);
        set_ammo_count(world, w, 0);
    }
    if let Some(mut mag) = world.get_mut::<Magazine>(w) {
        mag.ammo_type = itemid;
    }
    send_network_update_immediate(world, w);
    crate::item::removes::do_removes(world);
    inventory::server_update(world, player);
}

/// port: BaseProjectile.UnloadAmmo (`Item.ServerCommand "unload_ammo"`, no reload cooldown) —
/// the contents back to the player in stacks.
#[crate::probe::hit]
pub fn unload_ammo(world: &mut World, player: Entity, w: Entity) {
    let Some(m) = world.get::<Magazine>(w).copied() else {
        return;
    };
    if has_reload_cooldown(world, w)
        || !weapon_fields(world, w).is_some_and(|f| f.can_unload_ammo)
        || m.contents <= 0
    {
        return;
    }
    set_ammo_count(world, w, 0);
    send_network_update_immediate(world, w);
    give_in_stacks(world, player, m);
}

/// port: BaseProjectile.CollectedForCrafting — `UnloadAmmo` for an item outside the player's inventory; whether it did.
#[crate::probe::hit]
pub fn collected_for_crafting(world: &mut World, player: Entity, w: Entity) -> bool {
    let Some(m) = world.get::<Magazine>(w).copied().filter(|m| m.contents > 0) else { return false };
    if !weapon_fields(world, w).is_some_and(|f| f.can_unload_ammo) {
        return false;
    }
    set_ammo_count(world, w, 0);
    send_network_update_immediate(world, w);
    give_in_stacks(world, player, m);
    true
}

/// port: Item.UnloadAmmo — of a player's item, before it is removed.
#[crate::probe::hit]
pub fn item_unload_ammo(world: &mut World, player: Entity, w: Entity) {
    let Some(m) = world.get::<Magazine>(w).copied().filter(|m| m.contents > 0) else { return };
    set_ammo_count(world, w, 0);
    give_in_stacks(world, player, m);
}

fn give_in_stacks(world: &mut World, player: Entity, m: Magazine) {
    let stack = world
        .resource::<crate::truth::ItemDefinitions>()
        .get(m.ammo_type)
        .map_or(1, |d| d.stackable.max(1));
    let mut left = m.contents;
    while left > 0 {
        let n = left.min(stack);
        give_to_player(world, player, m.ammo_type, n);
        left -= n;
    }
}
