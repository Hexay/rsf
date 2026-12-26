//! `PlayerInventory.ItemCmd`: the drop command here, every other one handed back to the caller.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult};

use super::inventory::{PlayerInventory, server_update, update_active_item};
use super::{NetIds, world_item};
use crate::item::container_flags::IS_LOCKED;
use crate::item::item_flags;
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
pub fn item_cmd(world: &mut World, player: Entity, args: &[u8]) -> NetResult<Option<(u64, String)>> {
    if crate::combat::wounded::is_wounded(world, player) {
        return Ok(None);
    }
    let mut r = NetReader::new(args);
    let uid = r.u64()?;
    let cmd = r.game_string(256)?;
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return Ok(None);
    };
    let Some((from, i)) = inv.containers.find(uid) else {
        if cmd == crate::blueprints::study::COMMAND && crate::blueprints::study::reachable(world, player, uid) {
            let stopped = crate::plugins::player_hooks::item_action(world, player, uid, &cmd);
            return Ok((!stopped).then_some((uid, cmd)));
        }
        if cmd == "drop" {
            let amount = if r.remaining() >= 4 { Some(r.i32()?) } else { None };
            if !drop_blocked(world, player) {
                let angle = if r.remaining() >= 4 { r.f32()? } else { 0.0 };
                drop_from_loot(world, player, uid, amount, angle);
            }
        }
        return Ok(None);
    };
    let item = inv.containers.0[from].items[i].clone();
    if crate::plugins::player_hooks::item_action(world, player, uid, &cmd) {
        return Ok(None);
    }
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return Ok(None);
    };
    if item.has_flag(item_flags::IS_LOCKED) || inv.containers.0[from].flags & IS_LOCKED != 0 {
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
    // SplitItem(≤ 0) returns null: nothing drops, the gesture still plays.
    if amount <= 0 && amount < item.amount {
        super::rpc::signal_broadcast(world, player, super::rpc::SIGNAL_GESTURE, "drop_item", 0);
        return Ok(None);
    }
    let velocity = crate::item_physics::velocity::item_cmd_drop(world, player, angle);
    let eyes = eyes(world, player);
    if was_active {
        update_active_item(world, player, 0);
    }
    let answer = (amount < item.amount).then(|| crate::plugins::stack_hooks::item_split(world, player, &item, amount)).flatten();
    let split_uid = (amount < item.amount).then(|| world.resource_mut::<NetIds>().take().0);
    let dropped = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        if let Some(new_uid) = split_uid {
            inv.containers.split_with(&defs, uid, amount, new_uid, answer.as_ref())
        } else {
            inv.containers.0[from].remove(uid)
        }
    });
    match dropped {
        Some(d) if split_uid.is_some() => world_item::drop_moving(world, d, eyes, velocity),
        Some(d) => world_item::drop_held(world, d, (player, item.position), eyes, velocity),
        None => None,
    };
    super::rpc::signal_broadcast(world, player, super::rpc::SIGNAL_GESTURE, "drop_item", 0);
    // drop runs no ServerUpdate: main/belt go out on the next InventoryUpdate; wear's OnClothingChanged
    // invokes DeferredServerUpdate this frame
    if from == crate::item::moves::WEAR {
        server_update(world, player);
    }
    Ok(None)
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

/// ItemCmd "drop" of an item in the open loot container (`FindItemByUID` ends with
/// `loot.FindItem`): split off `amount` (all when `None`), dropped from the player's eyes, the
/// loot panel re-sent. Vanilla's drop branch has no `ServerUpdate`.
fn drop_from_loot(world: &mut World, player: Entity, uid: u64, amount: Option<i32>, angle: f32) {
    let Some(src) = crate::loot::deposit::open_loot(world, player) else {
        return;
    };
    let Some(mut loot) = world.get::<crate::loot::LootInventory>(src).map(|l| l.0.clone()) else {
        return;
    };
    let Some(i) = loot.find(uid) else {
        return;
    };
    if loot.is_locked() || loot.items[i].has_flag(item_flags::IS_LOCKED) {
        return;
    }
    let n = amount.unwrap_or(loot.items[i].amount);
    super::life_story::add_life_stat(world, player, "item_drop", 1);
    if n <= 0 && n < loot.items[i].amount {
        super::rpc::signal_broadcast(world, player, super::rpc::SIGNAL_GESTURE, "drop_item", 0);
        return;
    }
    let mut item = if n < loot.items[i].amount {
        loot.items[i].amount -= n;
        let mut part = loot.items[i].clone();
        part.amount = n;
        part.uid = world.resource_mut::<NetIds>().take().0;
        part
    } else {
        loot.items.remove(i)
    };
    loot.dirty = true;
    let split = item.uid != uid;
    let orig = loot.find(uid).map_or_else(|| item.clone(), |i| loot.items[i].clone());
    crate::base::storage::taken_out(world, src, &mut item, split);
    world.entity_mut(src).insert(crate::loot::LootInventory(loot));
    crate::loot::panel::mark_dirty(world, player);
    let velocity = crate::item_physics::velocity::item_cmd_drop(world, player, angle);
    let eyes = eyes(world, player);
    if split {
        world_item::drop_moving(world, item, eyes, velocity);
    } else {
        let slot = item.position;
        world_item::drop_held(world, item, (src, slot), eyes, velocity);
    }
    crate::base::storage::after_take(world, src, &orig, !split);
    super::rpc::signal_broadcast(world, player, super::rpc::SIGNAL_GESTURE, "drop_item", 0);
}
