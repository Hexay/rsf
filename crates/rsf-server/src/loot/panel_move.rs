//! Taking an item out of the open loot container (`PlayerInventory.MoveItem`).

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_net::{NetReader, NetResult};
use rsf_plugins::{Hook, subscribed};

use super::{Looting, clear, mark_dirty};
use crate::entity::bounds::{distance, eyes_position};
use crate::entity::inventory::{PlayerInventory, server_update};
use crate::building::errors::show_toast;
use crate::entity::move_guards::can_move_items_from;
use crate::entity::nested_loot;
use crate::entity::nested_move::Move;
use crate::entity::rpc_inventory::INVALID_CONTAINER;
use crate::item::{Item, item_flags};
use crate::item::moves::{MoveOpts, Moving};
use crate::plugins::action_hooks::{MoveArgs, can_move_item};
use crate::loot::{LootInventory, nested, swap};
use crate::truth::ItemDefinitions;

/// port: PlayerInventory.MoveItem for an item in the open loot container (`loot.FindItem`): to
/// the given player container (or the ideal one), split to `amount`. `false` when the item is
/// not loot (the caller's normal path). Args as MoveItem.
#[crate::probe::hit]
pub fn move_from_loot(world: &mut World, player: Entity, args: &[u8]) -> NetResult<bool> {
    if crate::entity::flags_port::is_transferring(world, player) {
        return Ok(true);
    }
    let mut r = NetReader::new(args);
    let (uid, container, slot) = (r.u64()?, r.u64()?, i32::from(r.i8()?));
    let amount = r.u32()? as i32;
    let modifier = r.i32()?;
    let Some(src) = world.get::<Looting>(player).and_then(|l| l.source) else {
        return Ok(false);
    };
    if world.get_entity(src).is_err() || distance(world, src, eyes_position(world, player)) > 3.0 {
        clear(world, player);
        return Ok(false);
    }
    if slot >= -1
        && subscribed(Hook::CanMoveItem)
        && let Some(item) = loot_item(world, player, src, uid)
        && can_move_item(world, player, &MoveArgs { uid, container, slot, amount, modifier }, Some(&item))
    {
        return Ok(true);
    }
    if crate::deployable::car_lift::loot::move_from(world, player, src, uid, container, slot, amount) {
        return Ok(true);
    }
    let src = crate::deployable::car_lift::loot::storage_with(world, player, uid).unwrap_or(src);
    let Some(LootInventory(mut c)) = world.get::<LootInventory>(src).cloned() else {
        let moved = crate::persist::sleeper_loot::move_from(world, player, src, uid, container, slot, amount)
            || crate::combat::corpse_loot::move_from(world, player, src, uid, container, slot, amount)
            || crate::vehicle::horse_inventory::loot::move_from(world, player, src, uid, container, slot, amount);
        return Ok(moved);
    };
    let root_locked = c.is_locked();
    // PlayerLoot.FindItem: nested contents too (an item in a backpack inside the box).
    let Some(holder) = nested::holder_mut(&mut c, uid) else {
        return Ok(false);
    };
    let Some(mut item) = holder.find(uid).map(|i| holder.items[i].clone()) else {
        return Ok(false);
    };
    let locked = root_locked || holder.is_locked() || item.has_flag(item_flags::IS_LOCKED);
    let (from, max_stack) = (holder.uid, holder.max_stackable(&item).max(1));
    if slot < -1 || locked || !can_move_items_from(world, player, src, &item) {
        return Ok(true);
    }
    let take = if amount <= 0 { item.amount } else { amount }.mono_clamp(1, max_stack).min(item.amount);
    let left = item.amount - take;
    let to = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| inv.containers.container_of_uid(container));
    if container != 0 && to.is_none() {
        let m = Move { uid, from, to: container, slot, amount: take };
        if nested_loot::run(world, player, src, &m, &item) {
            server_update(world, player);
        } else {
            tracing::debug!(target: "rsf_server::validate", "MoveItem from loot: no container {container}");
            show_toast(world, player, INVALID_CONTAINER, &[]);
        }
        return Ok(true);
    }
    if left == 0
        && let Some(to) = to
        && swap::from_loot(world, player, src, uid, to, slot)
    {
        server_update(world, player);
        return Ok(true);
    }
    let orig = item.clone();
    let answer = crate::plugins::stack_hooks::item_split(world, src, &item, take);
    item.amount = take;
    let mut kept_ownership = None;
    if left > 0 {
        // Item.SplitItem: the part taken is a new item with `take` of the ownership shares.
        item.uid = world.resource_mut::<crate::entity::NetIds>().take().0;
        item.ownership = item.ownership.as_ref().map(|_| Vec::new());
        let mut src_item = orig.clone();
        src_item.migrate_ownership(&mut item, take);
        kept_ownership = Some(src_item.ownership);
    }
    if let Some(part) = answer.as_ref().and_then(|a| a.part(world.resource::<ItemDefinitions>(), item.uid)) {
        item = part;
    }
    let (take, left) = (item.amount, answer.as_ref().map_or(left, |a| a.source_amount));
    crate::base::storage::taken_out(world, src, &mut item, left > 0 || answer.is_some());
    let moved_uid = item.uid;
    let mut gate = match to {
        Some(to) => crate::plugins::item_hooks::settle_accept(world, Some(player), |w, gate| {
            let Some(mut cs) = w.get::<PlayerInventory>(player).map(|i| i.containers.clone()) else { return };
            let defs = w.resource::<ItemDefinitions>();
            _ = cs.move_to_container_gated(defs, Moving::Loose(item.clone()), to, slot, MoveOpts::default(), gate);
        }),
        None => crate::item::gate::Gate::open(),
    };
    let rest = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        let res = match to {
            Some(to) => inv
                .containers
                .move_to_container_gated(&defs, Moving::Loose(item), to, slot, MoveOpts::default(), &mut gate)
                .map(|_| ()),
            None => inv.containers.give(&defs, item, None),
        };
        res.err()
    });
    let given = take - rest.as_ref().map_or(0, |r| r.amount);
    if given > 0
        && let Some(mut inv) = world.get_mut::<LootInventory>(src)
        && let Some(h) = nested::holder_mut(&mut inv.0, uid)
        && let Some(i) = h.find(uid)
    {
        let after = left + rest.as_ref().map_or(0, |r| r.amount);
        let whole = after <= 0;
        if whole {
            h.items.remove(i);
        } else {
            h.items[i].amount = after;
            if let Some(o) = kept_ownership {
                h.items[i].ownership = o;
            }
        }
        h.dirty = true;
        mark_dirty(world, player);
        crate::entity::held_parent::on_given_to_player(world, player, moved_uid);
        crate::base::storage::after_take(world, src, &orig, whole);
    }
    server_update(world, player);
    Ok(true)
}

/// The open loot source's item `uid` (`PlayerLoot.FindItem`): a box (nested too), a sleeper or a
/// corpse or a horse.
fn loot_item(world: &World, player: Entity, src: Entity, uid: u64) -> Option<Item> {
    if let Some(LootInventory(c)) = world.get::<LootInventory>(src) {
        let mut c = c.clone();
        return nested::holder_mut(&mut c, uid).and_then(|h| h.find(uid).map(|i| h.items[i].clone()));
    }
    world
        .get::<PlayerInventory>(src)
        .and_then(|inv| inv.containers.item(uid).cloned())
        .or_else(|| crate::combat::corpse_loot::find_item(world, src, uid).map(|(_, i)| i))
        .or_else(|| crate::vehicle::horse_inventory::loot::find_item(world, player, src, uid))
}
