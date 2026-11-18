//! Looting a sleeper: `BasePlayer.RPC_LootPlayer` opens the loot panel ("player_corpse") on its
//! main, wear and belt (`PlayerLoot.AddContainer`), and items come out through MoveItem. Not yet:
//! putting items into a sleeper.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::ItemContainer as ProtoContainer;

use crate::entity::inventory::{PlayerInventory, server_update};
use crate::entity::player::{Player, flags};
use crate::item::Item;
use crate::item::give::SplitAnswer;
use crate::item::moves::{BELT, MAIN, MoveOpts, Moving, WEAR};
use crate::item::save::save_container;
use crate::loot::panel::{clear, mark_dirty};
use crate::loot::pickup::can_interact;
use crate::truth::ItemDefinitions;

/// `StringPool.Get("RPC_LootPlayer")` (BasePlayer.OnRpcMessage).
pub const RPC_LOOT_PLAYER: u32 = 3_692_395_068;

/// port: BasePlayer.CanBeLooted — someone else, asleep or wounded (no mounts, gestures,
/// restraints or transfers here).
#[crate::probe::hit]
pub fn can_be_looted(world: &mut World, target: Entity, looter: Entity) -> bool {
    crate::plugins::route::can_be_looted(world, target, looter).unwrap_or_else(|| can_be_looted_unrouted(world, target, looter))
}

/// `can_be_looted`'s body (Harmony routing: plugins/route.rs): Oxide's CanLootPlayer, then ours.
pub fn can_be_looted_unrouted(world: &mut World, target: Entity, looter: Entity) -> bool {
    crate::plugins::action_hooks::can_loot_player(world, target, looter).unwrap_or_else(|| can_be_looted_vanilla(world, target, looter))
}

/// BasePlayer.CanBeLooted's own test.
fn can_be_looted_vanilla(world: &World, target: Entity, looter: Entity) -> bool {
    target != looter
        && world.get::<Player>(target).is_some_and(|p| {
            p.has(flags::SLEEPING) || p.has(crate::combat::wounded::WOUNDED)
        })
}

/// The containers `RPC_LootPlayer` adds, in its order: main, wear, belt.
pub fn containers(world: &World, target: Entity) -> Vec<ProtoContainer> {
    world
        .get::<PlayerInventory>(target)
        .filter(|_| world.get::<Player>(target).is_some())
        .map(|inv| [MAIN, WEAR, BELT].map(|i| save_container(&inv.containers.0[i])).to_vec())
        .unwrap_or_default()
}

/// port: BasePlayer.RPC_LootPlayer (guard IsVisible(3)) — `StartLootingEntity`, the three
/// containers, `SendImmediate`, `RPC_OpenLootPanel("player_corpse")`. `false`: not a player.
#[crate::probe::hit]
pub fn rpc_loot_player(world: &mut World, looter: Entity, target: Entity) -> bool {
    if world.get::<Player>(target).is_none() {
        return false;
    }
    if !crate::rpc_surface::guards::test(world, looter, target, RPC_LOOT_PLAYER, crate::rpc_surface::Guard::IsVisible(3.0))
        || !can_interact(world, looter)
        || !can_be_looted(world, target, looter)
    {
        return true;
    }
    clear(world, looter);
    crate::notify::contacts_rpc::on_start_being_looted(world, looter, target);
    crate::loot::panel::start_looting(world, looter, target);
    crate::plugins::world_hooks::loot_player(world, target, looter);
    crate::loot::panel::send_update(world, looter);
    crate::loot::panel::open_panel(world, looter, "player_corpse");
    true
}

/// port: PlayerInventory.MoveItem of an item in a looted sleeper's containers: taken out of the
/// sleeper (split to `amount`), into the looter's `container` (or the ideal one). `false` when
/// `uid` is none of the sleeper's items.
#[crate::probe::hit]
pub fn move_from(world: &mut World, looter: Entity, src: Entity, uid: u64, container: u64, slot: i32, amount: i32) -> bool {
    let Some(mut item) = world
        .get::<PlayerInventory>(src)
        .and_then(|inv| inv.containers.item(uid).cloned())
    else {
        return false;
    };
    if slot < -1 {
        return true;
    }
    let take = if amount <= 0 { item.amount } else { amount.clamp(1, item.amount) };
    let (had, answer) = (item.amount, crate::plugins::stack_hooks::item_split(world, src, &item, take));
    if take < item.amount {
        // Item.SplitItem: the part taken is a new item.
        item.uid = world.resource_mut::<crate::entity::NetIds>().take().0;
        item.held_entity = 0;
    }
    item.amount = take;
    if let Some(part) = answer.as_ref().and_then(|a| a.part(world.resource::<ItemDefinitions>(), item.uid)) {
        item = part;
    }
    let take = item.amount;
    let moved = item.uid;
    let to = world
        .get::<PlayerInventory>(looter)
        .and_then(|inv| inv.containers.container_of_uid(container));
    let rest: Option<Item> = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(looter)?;
        let res = match to {
            Some(to) => inv
                .containers
                .move_to_container(&defs, Moving::Loose(item), to, slot, MoveOpts::default())
                .map(|_| ()),
            None => inv.containers.give(&defs, item, None),
        };
        res.err()
    });
    let rest = rest.as_ref().map_or(0, |r| r.amount);
    let (given, left) = (take - rest, SplitAnswer::source_after(answer.as_ref(), had, take, rest));
    if given > 0
        && let Some(mut inv) = world.get_mut::<PlayerInventory>(src)
        && let Some((c, i)) = inv.containers.find(uid)
    {
        if left <= 0 {
            inv.containers.0[c].items.remove(i);
            if inv.active_item == uid {
                inv.active_item = 0;
            }
        } else {
            inv.containers.0[c].items[i].amount = left;
        }
        inv.containers.0[c].dirty = true;
        crate::entity::held_parent::on_given_to_player(world, looter, moved);
    }
    mark_dirty(world, looter);
    server_update(world, looter);
    true
}
