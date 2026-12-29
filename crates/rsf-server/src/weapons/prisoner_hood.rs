//! The hood one player puts on a cuffed other one, or takes off them.

use bevy_ecs::prelude::*;

use crate::entity::inventory::PlayerInventory;
use crate::entity::player_belt::get_restraint_item;
use crate::entity::player_flags::is_restrained;
use crate::entity::player_inv_find::find_item_by_item_id;
use crate::entity::{NetId, NetIndex, held_parent, kill, player_inv_events, world_item};
use crate::gather::give::{GiveReason, give_item, place};
use crate::item::gate::Gate;
use crate::item::moves::{BELT, MAIN, MoveOpts, Moving, WEAR};
use crate::item::{Item, container_flags};
use crate::notify::gesture::{set_locked, set_locked_by_restraint};
use crate::plugins::item_hooks::settle_accept;
use crate::truth::ItemDefinitions;

/// `Handcuffs.PrisonerHoodItemID`.
pub const PRISONER_HOOD_ITEM_ID: i32 = -892_718_768;

/// port: PlayerInventory.GetEquippedPrisonerHoodItem
#[crate::probe::hit]
pub fn get_equipped_prisoner_hood_item(world: &World, player: Entity) -> Option<&Item> {
    world.get::<PlayerInventory>(player)?.containers.0[WEAR].items.iter().find(|i| i.itemid == PRISONER_HOOD_ITEM_ID)
}

/// port: PlayerInventory.GetUsableHoodItem
#[crate::probe::hit]
pub fn get_usable_hood_item(world: &World, player: Entity) -> Option<&Item> {
    find_item_by_item_id(world, player, PRISONER_HOOD_ITEM_ID)
}

/// port: BasePlayer.RPC_ReqRemoveHood
#[crate::probe::hit]
pub fn rpc_req_remove_hood(world: &mut World, player: Entity, target: Entity) {
    if player != target {
        remove_and_return_prisoner_hood(world, target, player);
    }
}

/// port: BasePlayer.RemoveAndReturnPrisonerHood
#[crate::probe::hit]
fn remove_and_return_prisoner_hood(world: &mut World, target: Entity, return_to: Entity) {
    if !is_restrained(world, target) {
        return;
    }
    let Some(uid) = get_equipped_prisoner_hood_item(world, target).map(|i| i.uid) else { return };
    let was_locked = set_wear_locked(world, target, false);
    if let Some(hood) = take(world, target, uid) {
        give_item(world, return_to, hood, GiveReason::Generic);
    }
    set_wear_locked(world, target, was_locked);
}

/// port: BasePlayer.RPC_ReqEquipHood
#[crate::probe::hit]
pub fn rpc_req_equip_hood(world: &mut World, player: Entity, target: Entity) {
    equip_prisoner_hood(world, target, player);
}

/// port: BasePlayer.EquipPrisonerHood
#[crate::probe::hit]
fn equip_prisoner_hood(world: &mut World, target: Entity, placing: Entity) {
    if !is_restrained(world, target) || get_equipped_prisoner_hood_item(world, target).is_some() {
        return;
    }
    let Some(hood) = get_usable_hood_item(world, placing).map(|i| i.uid) else { return };
    set_locked_by_restraint(world, target, false);
    if !move_to_belt(world, placing, target, hood)
        && let Some(slot) = belt_item_to_replace(world, target)
    {
        if !move_to_main(world, target, slot)
            && let Some(item) = take(world, target, slot)
        {
            drop_and_toss_upwards(world, item, target);
        }
        move_to_belt(world, placing, target, hood);
    }
    set_locked_by_restraint(world, target, true);
}

/// The item in belt slot 0, or the one in slot 1 when slot 0 holds the locked cuffs.
fn belt_item_to_replace(world: &World, player: Entity) -> Option<u64> {
    let belt = &world.get::<PlayerInventory>(player)?.containers.0[BELT];
    let at = |slot| belt.slot(slot).map(|i| &belt.items[i]);
    let first = at(0)?;
    let restraint = get_restraint_item(world, player).and_then(|e| world.get::<crate::entity::Networkable>(e)).map(|n| n.id.0);
    if restraint == Some(first.held_entity) { at(1) } else { Some(first) }.map(|i| i.uid)
}

fn set_wear_locked(world: &mut World, player: Entity, locked: bool) -> bool {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return false };
    let wear = &mut inv.containers.0[WEAR];
    let was = wear.flags & container_flags::IS_LOCKED != 0;
    set_locked(wear, locked);
    was
}

/// `Item.RemoveFromContainer`. `svActiveItemID` stays: the owner's next tick clears it and sends their update.
pub(super) fn take(world: &mut World, player: Entity, uid: u64) -> Option<Item> {
    let mut inv = world.get_mut::<PlayerInventory>(player)?;
    let (c, _) = inv.containers.find(uid)?;
    let mut item = inv.containers.0[c].remove(uid)?;
    held_parent::on_left_player(world, &mut item);
    if c == WEAR {
        player_inv_events::on_clothing_changed(world, player);
    }
    Some(item)
}

fn try_move(world: &World, to: Entity, mv: Moving, (container, slot): (usize, i32), opts: MoveOpts, gate: &mut Gate) -> bool {
    world.get::<PlayerInventory>(to).is_some_and(|inv| {
        let moved = inv.containers.clone().move_to_container_gated(world.resource::<ItemDefinitions>(), mv, container, slot, opts, gate);
        matches!(moved, Ok(true))
    })
}

/// `item.MoveToContainer(containerBelt)` of `from`'s item into `to`'s belt.
pub(super) fn move_to_belt(world: &mut World, from: Entity, to: Entity, uid: u64) -> bool {
    if from == to {
        return move_within(world, to, uid, BELT);
    }
    let Some(item) = world.get::<PlayerInventory>(from).and_then(|inv| inv.containers.item(uid)).cloned() else { return false };
    let mut gate = settle_accept(world, Some(to), |w, gate| _ = try_move(w, to, Moving::Loose(item.clone()), (BELT, -1), MoveOpts::default(), gate));
    if !try_move(world, to, Moving::Loose(item), (BELT, -1), MoveOpts::default(), &mut gate) {
        return false;
    }
    let Some(item) = take(world, from, uid) else { return false };
    let into = |cs: &mut crate::item::moves::Containers, defs: &ItemDefinitions, item| {
        cs.move_to_container_gated(defs, Moving::Loose(item), BELT, -1, MoveOpts::default(), &mut gate).map(|_| ())
    };
    let moved = place(world, to, item, into).is_ok();
    if moved {
        on_belt_item_added(world, to, uid);
    }
    moved
}

/// port: PlayerInventory.OnBeltItemAddedOrRemoved — only the hood has `ItemModForceWearFromBelt`.
/// TODO(exact): called for the cuffs and the hood alone, not for every way into a restrained player's belt.
#[crate::probe::hit]
fn on_belt_item_added(world: &mut World, player: Entity, uid: u64) {
    let hood = world.get::<PlayerInventory>(player).and_then(|inv| inv.containers.item(uid)).is_some_and(|i| i.itemid == PRISONER_HOOD_ITEM_ID);
    if !hood || !is_restrained(world, player) {
        return;
    }
    let was_locked = set_wear_locked(world, player, false);
    if !move_within(world, player, uid, WEAR) {
        move_to_slot(world, player, uid, WEAR, 0, MoveOpts { allow_stack: false, ..Default::default() });
    }
    if was_locked {
        set_wear_locked(world, player, true);
    }
}

/// `item.MoveToContainer(containerMain)` within one player.
pub(super) fn move_to_main(world: &mut World, player: Entity, uid: u64) -> bool {
    move_within(world, player, uid, MAIN)
}

fn move_within(world: &mut World, player: Entity, uid: u64, to: usize) -> bool {
    move_to_slot(world, player, uid, to, -1, MoveOpts::default())
}

fn move_to_slot(world: &mut World, player: Entity, uid: u64, to: usize, slot: i32, opts: MoveOpts) -> bool {
    let Some((from, held)) = world.get::<PlayerInventory>(player).and_then(|inv| {
        let (c, i) = inv.containers.find(uid)?;
        Some((c, inv.containers.0[c].items[i].held_entity))
    }) else {
        return false;
    };
    let mv = || Moving::In { container: from, uid };
    let mut gate = settle_accept(world, Some(player), |w, gate| _ = try_move(w, player, mv(), (to, slot), opts, gate));
    let moved = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        world
            .get_mut::<PlayerInventory>(player)
            .is_some_and(|mut inv| matches!(inv.containers.move_to_container_gated(&defs, mv(), to, slot, opts, &mut gate), Ok(true)))
    });
    if !moved {
        return false;
    }
    if world.get::<PlayerInventory>(player).is_some_and(|inv| inv.containers.find(uid).is_some()) {
        held_parent::moved_within_player(world, player, uid);
    } else if let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(held)) {
        kill::kill(world, e);
    }
    if from == WEAR || to == WEAR {
        player_inv_events::on_clothing_changed(world, player);
    }
    true
}

/// port: Item.DropAndTossUpwards — `force` 2, from `player`'s position.
#[crate::probe::hit]
pub(super) fn drop_and_toss_upwards(world: &mut World, item: Item, player: Entity) {
    let Some(from) = crate::entity::bounds::position(world, player) else { return };
    let f = crate::rand::value(world, "Item.DropAndTossUpwards") * std::f32::consts::PI * 2.0;
    let velocity = rsf_physics::v3(rsf_unity::mathf::sin(f), 1.0, rsf_unity::mathf::cos(f)) * 2.0;
    let at = from + rsf_physics::Vec3::UP * 0.1;
    world_item::drop_moving(world, item, at.into(), velocity);
}
