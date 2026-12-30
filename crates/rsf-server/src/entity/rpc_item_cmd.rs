//! `PlayerInventory.ItemCmd`: the drop command here, every other one handed back to the caller.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;

use super::inventory::{PlayerInventory, server_update, update_active_item};
use super::nested_loot::find;
use super::rpc_server::RpcError;
use super::{NetIds, world_item};
use crate::item::container_flags::IS_LOCKED;
use crate::item::give::split_item;
use crate::item::item_flags;
use crate::loot::nested::holder_mut;
use crate::loot::reach::{self, Root};
use crate::math::Vec3;
use crate::truth::ItemDefinitions;

/// `GamePhysics.LineOfSight`'s mask in ItemCmd's drop branch.
const DROP_LOS_MASK: i32 = 1_218_519_041;

/// port: PlayerInventory.ItemCmd — args `ItemID, String command`, for "drop" an optional
/// `Int32 amount` and `Float` angle (`GetDropVelocity`). A wounded player and locked items
/// refuse; drop needs the feet→eyes line of sight (unless mounted or parented), splits a
/// partial amount, then the `drop_item` gesture. Any other command comes back as
/// `(item uid, command)`: the caller runs `Item.ServerCommand`, then `ServerUpdate`.
#[crate::probe::hit]
pub fn item_cmd(world: &mut World, player: Entity, args: &[u8]) -> Result<Option<(u64, String)>, RpcError> {
    if crate::combat::wounded::is_wounded(world, player) {
        return Ok(None);
    }
    let mut r = NetReader::new(args);
    let uid = r.u64()?;
    let cmd = r.game_string(256)?;
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return Ok(None);
    };
    let own = inv.containers.0.iter().enumerate().find_map(|(c, top)| {
        let (parent, _) = find(top, None, uid)?;
        let inside = parent.map_or(Some(top), |p| p.contents.as_deref())?;
        Some((c, parent.cloned(), inside.uid, inside.flags, inside.items[inside.find(uid)?].clone()))
    });
    let Some((from, parent, inside, flags, item)) = own else {
        let allowed = reachable(world, player, uid) && !crate::plugins::player_hooks::item_action(world, player, uid, &cmd);
        if cmd != "drop" || !allowed {
            return Ok(allowed.then_some((uid, cmd)));
        }
        let amount = if r.remaining() >= 4 { Some(r.i32()?) } else { None };
        if !drop_blocked(world, player) {
            let angle = if r.remaining() >= 4 { r.f32()? } else { 0.0 };
            drop_from_loot(world, player, uid, amount, angle)?;
        }
        return Ok(None);
    };
    if super::player_stall::is_restrained_or_surrendering(world, player) || crate::plugins::player_hooks::item_action(world, player, uid, &cmd) {
        return Ok(None);
    }
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return Ok(None);
    };
    if item.has_flag(item_flags::IS_LOCKED) || flags & IS_LOCKED != 0 {
        return Ok(None);
    }
    if cmd != "drop" {
        return Ok(Some((uid, cmd)));
    }
    let amount = if r.remaining() >= 4 {
        r.i32()?
    } else {
        item.amount
    };
    if drop_blocked(world, player) {
        return Ok(None);
    }
    let angle = if r.remaining() >= 4 { r.f32()? } else { 0.0 };
    let was_active = inv.active_item == uid;
    super::life_story::add_life_stat(world, player, "item_drop", 1);
    split_asserts(amount, item.amount)?;
    let velocity = crate::item_physics::velocity::item_cmd_drop(world, player, angle);
    let eyes = eyes(world, player);
    if was_active {
        update_active_item(world, player, 0);
    }
    let answer = (amount < item.amount).then(|| crate::plugins::stack_hooks::item_split(world, player, &item, amount)).flatten();
    let split_uid = (amount < item.amount).then(|| world.resource_mut::<NetIds>().take().0);
    let dropped = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        let top = &mut inv.containers.0[from];
        let c = holder_mut(top, uid)?;
        let out = if let Some(new_uid) = split_uid {
            let i = c.find(uid)?;
            let out = split_item(&defs, &mut c.items[i], amount, new_uid, answer.as_ref())?;
            c.dirty = true;
            out
        } else {
            c.remove(uid)?
        };
        top.dirty = true;
        Some(out)
    });
    match (dropped, &parent) {
        (Some(mut d), _) if split_uid.is_some() => {
            crate::item_create::on_item_created(world, &mut d);
            world_item::drop_moving(world, d, eyes, velocity)
        }
        (Some(d), Some(p)) => {
            let e = world_item::drop_nested(world, d, (player, p, item.position), eyes, velocity);
            // RemoveFromContainer's onItemAddedRemoved, then ItemCmd's own
            super::nested_move::mods_changed(world, player, inside, 2);
            e
        }
        (Some(d), None) => world_item::drop_held(world, d, (player, item.position), eyes, velocity),
        (None, _) => None,
    };
    super::rpc::signal_broadcast(world, player, super::rpc::SIGNAL_GESTURE, "drop_item", 0);
    // drop runs no ServerUpdate: main/belt go out on the next InventoryUpdate; wear's OnClothingChanged
    // invokes DeferredServerUpdate this frame
    if from == crate::item::moves::WEAR && (parent.is_none() || split_uid.is_none()) {
        server_update(world, player);
    }
    Ok(None)
}

/// `FindItemByUID` finds `uid` in the open loot, unlocked, and `CanMoveItemsFrom` lets the player at it.
fn reachable(world: &mut World, player: Entity, uid: u64) -> bool {
    let Some(found) = reach::find(world, player, uid).filter(|f| !f.locked) else { return false };
    match found.parent.root {
        Root::Own(_) => true,
        Root::Loot(r) => super::move_guards::may_command(world, player, r.holder(), &found.item),
    }
}

/// Item.SplitItem's `Assert.IsTrue(split_Amount > 0)`, which throws.
fn split_asserts(split: i32, amount: i32) -> Result<(), RpcError> {
    if split < amount && split <= 0 { Err(RpcError::InHandler("ItemCmd")) } else { Ok(()) }
}

/// `!isMounted && !HasParent() && !GamePhysics.LineOfSight(transform.position, eyes.position)`.
fn drop_blocked(world: &World, player: Entity) -> bool {
    if world.get::<crate::vehicle::mount::Mounted>(player).is_some() || crate::parent::of(world, player).is_some() {
        return false;
    }
    let Some(feet) = super::bounds::position(world, player) else {
        return false;
    };
    let eyes = super::bounds::eyes_position(world, player);
    let physics = world.resource::<crate::physics::Physics>();
    let blocked = !physics.game().line_of_sight(feet, eyes, DROP_LOS_MASK, 0.0, 0.0, None);
    if blocked {
        tracing::debug!(target: "rsf_server::validate", "ItemCmd drop: no line of sight feet {feet:?} → eyes {eyes:?}");
    }
    blocked
}

/// port: BasePlayer.GetDropPosition — `eyes.position`.
#[crate::probe::hit]
fn eyes(world: &World, player: Entity) -> Vec3 {
    super::bounds::eyes_position(world, player).into()
}

/// The same out of any other kind of looted container.
fn drop_from_other(world: &mut World, player: Entity, uid: u64, amount: Option<i32>, angle: f32) -> Result<(), RpcError> {
    let Some(item) = reach::item(world, player, uid) else { return Ok(()) };
    let n = amount.unwrap_or(item.amount);
    super::life_story::add_life_stat(world, player, "item_drop", 1);
    split_asserts(n, item.amount)?;
    let velocity = crate::item_physics::velocity::item_cmd_drop(world, player, angle);
    let eyes = eyes(world, player);
    crate::loot::drop::drop_out(world, player, uid, n, eyes, velocity);
    super::rpc::signal_broadcast(world, player, super::rpc::SIGNAL_GESTURE, "drop_item", 0);
    Ok(())
}

/// ItemCmd "drop" of an item in the open loot container (`FindItemByUID` ends with
/// `loot.FindItem`): split off `amount` (all when `None`), dropped from the player's eyes, the
/// loot panel re-sent. Vanilla's drop branch has no `ServerUpdate`.
fn drop_from_loot(world: &mut World, player: Entity, uid: u64, amount: Option<i32>, angle: f32) -> Result<(), RpcError> {
    let open = crate::loot::deposit::open_loot(world, player);
    let opened = open.and_then(|src| Some((src, crate::loot::source::get(world, player, src).cloned()?)));
    let Some((src, mut loot)) = opened.filter(|(_, c)| find(c, None, uid).is_some()) else {
        return drop_from_other(world, player, uid, amount, angle);
    };
    let parent = find(&loot, None, uid).and_then(|(p, _)| p.cloned());
    let Some((c, i)) = holder_mut(&mut loot, uid).and_then(|c| c.find(uid).map(|i| (c, i))) else {
        return Ok(());
    };
    if c.is_locked() || c.items[i].has_flag(item_flags::IS_LOCKED) {
        return Ok(());
    }
    let n = amount.unwrap_or(c.items[i].amount);
    super::life_story::add_life_stat(world, player, "item_drop", 1);
    split_asserts(n, c.items[i].amount)?;
    let mut item = if n < c.items[i].amount {
        c.items[i].amount -= n;
        let mut part = c.items[i].clone();
        part.amount = n;
        part.uid = world.resource_mut::<NetIds>().take().0;
        part
    } else {
        c.items.remove(i)
    };
    c.dirty = true;
    let inside = c.uid;
    let split = item.uid != uid;
    let orig = c.find(uid).map_or_else(|| item.clone(), |i| c.items[i].clone());
    loot.dirty = true;
    crate::base::storage::taken_out(world, src, &mut item, split);
    crate::loot::source::set(world, player, src, loot);
    crate::loot::panel::mark_dirty(world, player);
    let velocity = crate::item_physics::velocity::item_cmd_drop(world, player, angle);
    let eyes = eyes(world, player);
    if split {
        world_item::drop_moving(world, item, eyes, velocity);
    } else {
        let slot = item.position;
        if let Some(p) = &parent {
            world_item::drop_nested(world, item, (src, p, slot), eyes, velocity);
            // RemoveFromContainer's onItemAddedRemoved, then ItemCmd's own
            (0..2).for_each(|_| super::nested_loot::box_mods_changed(world, player, src, inside));
        } else {
            world_item::drop_held(world, item, (src, slot), eyes, velocity);
        }
    }
    if parent.is_none() {
        crate::base::storage::after_take(world, src, &orig, !split);
    }
    super::rpc::signal_broadcast(world, player, super::rpc::SIGNAL_GESTURE, "drop_item", 0);
    Ok(())
}
