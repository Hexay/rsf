//! Looting a sleeper: `BasePlayer.RPC_LootPlayer` opens the loot panel ("player_corpse") on its
//! main, wear and belt (`PlayerLoot.AddContainer`), and items come out through MoveItem. Not yet:
//! putting items into a sleeper.

use bevy_ecs::prelude::*;

use crate::combat::safe_zone::manually_check_safezone;
use crate::combat::safe_zone_loot::refuses_looter;
use crate::entity::flags_port::is_transferring;
use crate::entity::move_guards;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, flags};
use crate::entity::player_flags::is_loading_after_transfer;
use crate::entity::player_stall::is_restrained_or_surrendering;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::loot::component_take::{settle_in, take_out};
use crate::loot::panel::clear;
use crate::loot::player_loot::{LootRef, add_container};
use crate::loot::pickup::can_interact;
use crate::world::safe_zone_trigger::in_safe_zone;

/// `StringPool.Get("RPC_LootPlayer")` (BasePlayer.OnRpcMessage).
pub const RPC_LOOT_PLAYER: u32 = 3_692_395_068;

/// port: BasePlayer.CanBeLooted — someone else, asleep, wounded, restrained or surrendering; not while
/// the looter's seat blocks it or the target is transferring.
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
    let Some(p) = world.get::<Player>(target) else { return false };
    target != looter
        && !crate::combat::drop_loot::blocked_by_mountable(world, looter)
        && (p.has(crate::combat::wounded::WOUNDED) || p.has(flags::SLEEPING) || is_restrained_or_surrendering(world, target))
        && !is_loading_after_transfer(world, target)
        && !is_transferring(world, target)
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
    let owner = world.get::<Player>(target).map_or(0, |p| p.userid);
    let there = in_safe_zone(world, target) || manually_check_safezone(world, target);
    if refuses_looter(world, looter, owner, there) {
        return true;
    }
    crate::notify::contacts_rpc::on_start_being_looted(world, looter, target);
    if crate::combat::wounded::is_crawling(world, target) {
        crate::combat::wounded::go_to_incapacitated(world, target);
    }
    crate::craft::crafter::cancel_all(world, target);
    crate::loot::panel::start_looting(world, looter, target);
    for i in [MAIN, WEAR, BELT] {
        add_container(world, looter, LootRef::Player(target, i));
    }
    crate::plugins::world_hooks::loot_player(world, target, looter);
    crate::loot::panel::send_update(world, looter);
    crate::entity::loot_rads::radioactive_loot_check(world, looter);
    crate::loot::panel::open_panel(world, looter, "player_corpse");
    true
}

/// port: PlayerInventory.MoveItem of an item in a looted sleeper's containers: taken out of the
/// sleeper (split to `amount`), into the looter's `container` (or the ideal one). `false` when
/// `uid` is none of the sleeper's items.
#[crate::probe::hit]
pub fn move_from(world: &mut World, looter: Entity, src: Entity, uid: u64, container: u64, slot: i32, amount: i32) -> bool {
    let Some(item) = world
        .get::<PlayerInventory>(src)
        .and_then(|inv| inv.containers.item(uid).cloned())
    else {
        return false;
    };
    if slot < -1 || move_guards::locked_in_player(world, src, uid) || !move_guards::may_take(world, looter, src, &item) {
        return true;
    }
    take_out(world, looter, src, item, container, slot, amount, |world, left| {
        let Some(mut inv) = world.get_mut::<PlayerInventory>(src) else { return };
        let Some((c, _)) = inv.containers.find(uid) else { return };
        let gone = left.amount <= 0;
        if gone && inv.active_item == uid {
            inv.active_item = 0;
        }
        let worn = c == WEAR && inv.containers.0[c].find(uid).is_some();
        settle_in(&mut inv.containers.0[c], uid, left);
        if gone && worn {
            crate::entity::player_inv_events::on_clothing_changed(world, src);
        }
    })
}
