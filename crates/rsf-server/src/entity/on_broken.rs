//! A player's item reaching zero condition (`Item.OnBroken`).

use bevy_ecs::prelude::*;

use super::held_parent::{on_given_to_player, on_left_player};
use super::inventory::PlayerInventory;
use super::{NetId, NetIndex, Transform};
use crate::base::flags;
use crate::building::errors::show_toast;
use crate::combat::effects::run_on;
use crate::combat::player::body_forward;
use crate::item::Item;
use crate::item::graph::container_flags::cflag::NO_BROKEN_ITEMS;
use crate::item::moves::{MAIN, MoveOpts, Moving, WEAR};
use crate::loot::nested;
use crate::truth::ItemDefinitions;
use rsf_physics::Vec3;

const ACTIVE_ITEM_BROKEN: (&str, &str) = ("error_activeitembroken", "Your active item was broken!");
const ITEM_BREAK: &str = "assets/bundled/prefabs/fx/item_break.prefab";
const ARMOR_BREAK: &str = "assets/bundled/prefabs/fx/armor_break.prefab";

/// port: Item.OnBroken — of `player`'s item `uid`.
/// TODO(exact): a wearable's own `breakEffect` and `ItemModEntity.destroyEntityWhenBroken` (no item sets either).
#[crate::probe::hit]
pub fn on_broken(world: &mut World, player: Entity, uid: u64) {
    let Some(inv) = world.get::<PlayerInventory>(player) else { return };
    let Some(item) = nested::item(&inv.containers, uid).cloned() else { return };
    let Some((_, max)) = item.condition else { return };
    let active = inv.active().is_some_and(|a| a.uid == uid);
    let worn = inv.containers.0[WEAR].find(uid).is_some();
    let parent_flags = nested::parent(&inv.containers, uid).map_or(0, |c| c.flags);
    let held = world.resource::<NetIndex>().0.get(&NetId(item.held_entity)).copied().filter(|_| item.held_entity != 0);
    if let Some(e) = held {
        flags::set(world, e, flags::BROKEN, true);
    }
    if active {
        run_on(world, ITEM_BREAK, player, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
        show_toast(world, player, ACTIVE_ITEM_BROKEN, &[]);
    }
    let Some(def) = world.resource::<ItemDefinitions>().get(item.itemid) else { return };
    let (wearable, repairable) = (def.wearable, def.repairable || def.mod_fields("ItemModRepair").is_some());
    let break_effect = def.break_effect.clone();
    if worn && wearable {
        run_on(world, ARMOR_BREAK, player, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    }
    if let Some(path) = break_effect {
        run_on(world, &path, player, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    }
    if !repairable || max <= 5.0 {
        if let Some(w) = held {
            crate::guns::load::item_unload_ammo(world, player, w);
        }
        let root = world.get::<PlayerInventory>(player).and_then(|i| i.containers.0.iter().position(|c| nested::holds(c, uid)));
        if let (Some(root), Some((item, _))) = (root, take(world, player, uid)) {
            crate::building::pay::remove_item(world, &item);
            crate::item::removes::queue(world, player, root);
        }
    } else if parent_flags & NO_BROKEN_ITEMS != 0 {
        leave_container(world, player, uid);
    }
}

/// Out of the container directly holding it; that container's uid.
fn take(world: &mut World, player: Entity, uid: u64) -> Option<(Item, u64)> {
    let mut inv = world.get_mut::<PlayerInventory>(player)?;
    let c = inv.containers.0.iter_mut().find_map(|c| nested::holder_mut(c, uid))?;
    Some((c.remove(uid)?, c.uid))
}

/// Out of a gun's or armour's contents: to the main container, else dropped.
fn leave_container(world: &mut World, player: Entity, uid: u64) {
    let Some((mut item, from)) = take(world, player, uid) else { return };
    on_left_player(world, &mut item);
    let moved = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        Some(inv.containers.move_to_container(&defs, Moving::Loose(item), MAIN, -1, MoveOpts::default()))
    });
    match moved {
        Some(Err(item)) => {
            let Some(at) = world.get::<Transform>(player).map(|t| t.position) else { return };
            let velocity = body_forward(world, player) * 1.5;
            super::world_item::drop_moving(world, item, at, velocity);
        }
        Some(Ok(_)) => on_given_to_player(world, player, uid),
        None => {}
    }
    super::nested_move::mods_changed(world, player, from, 1);
}

/// port: ConVar.Global.breakitem
#[crate::probe::hit]
pub fn break_active_item(world: &mut World, player: Entity) {
    let Some(item) = world.get::<PlayerInventory>(player).and_then(|i| i.active()).cloned() else { return };
    if let Some((condition, _)) = item.condition {
        super::held::item_lose_condition(world, player, item.uid, condition);
    }
}
