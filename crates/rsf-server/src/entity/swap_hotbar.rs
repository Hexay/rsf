//! `PlayerInventory.SwapHotbar` (admin/developer only) → `SwapHotbarWithMainRow`: the belt and
//! main's last row trade places.

use bevy_ecs::prelude::*;

use super::held_parent::{moved_within_player, on_given_to_player, on_left_player};
use super::inventory::{PlayerInventory, server_update, update_active_item};
use super::player::{Player, flags};
use crate::item::Item;
use crate::item::moves::{BELT, MAIN, MoveOpts, Moving};
use crate::truth::ItemDefinitions;

/// port: PlayerInventory.SwapHotbar
#[crate::probe::hit]
pub fn swap_hotbar(world: &mut World, player: Entity) {
    let admin = world
        .get::<Player>(player)
        .is_some_and(|p| p.has(flags::IS_ADMIN) || p.has(flags::IS_DEVELOPER));
    if admin {
        swap_hotbar_with_main_row(world, player);
    }
}

/// port: PlayerInventory.SwapHotbarWithMainRow — the belt's items come out slot by slot, main's
/// row `main.capacity - belt.capacity ..` moves onto the belt's same slots, then the lifted items
/// go into that row (else `GiveItem`, else dropped).
#[crate::probe::hit]
pub fn swap_hotbar_with_main_row(world: &mut World, player: Entity) {
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return;
    };
    let [main, belt, _] = &inv.containers.0;
    let row = main.capacity - belt.capacity;
    if belt.is_locked() || main.is_locked() || row < 0 {
        return;
    }
    let width = belt.capacity;
    update_active_item(world, player, 0);
    let mut lifted: Vec<Option<Item>> = Vec::new();
    for j in 0..width {
        let item = world.get_mut::<PlayerInventory>(player).and_then(|mut inv| {
            let uid = inv.containers.0[BELT].slot(j).map(|i| inv.containers.0[BELT].items[i].uid)?;
            inv.containers.0[BELT].remove(uid)
        });
        lifted.push(item.map(|mut item| {
            on_left_player(world, &mut item);
            item
        }));
    }
    for j in 0..width {
        let uid = world.get::<PlayerInventory>(player).and_then(|inv| {
            let c = &inv.containers.0[MAIN];
            c.slot(row + j).map(|i| c.items[i].uid)
        });
        let Some(uid) = uid else { continue };
        let moved = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let mut inv = world.get_mut::<PlayerInventory>(player)?;
            let mv = Moving::In { container: MAIN, uid };
            inv.containers.move_to_container(&defs, mv, BELT, j, MoveOpts::default()).ok()
        });
        if moved == Some(true) {
            moved_within_player(world, player, uid);
        }
    }
    for (k, item) in (0..).zip(lifted) {
        let Some(item) = item else { continue };
        let uid = item.uid;
        let rest = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
                return Some(item);
            };
            let rest = match inv.containers.move_to_container(&defs, Moving::Loose(item), MAIN, row + k, MoveOpts::default()) {
                Ok(_) => return None,
                Err(rest) => rest,
            };
            inv.containers.give(&defs, rest, None).err()
        });
        match rest {
            None => on_given_to_player(world, player, uid),
            Some(rest) => {
                let at = world.get::<super::Transform>(player).map(|t| t.position).unwrap_or_default();
                super::world_item::drop(world, rest, at);
            }
        }
    }
    server_update(world, player);
}
