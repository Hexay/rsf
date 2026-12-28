//! Looting a car lift (`lootingPlayers`): the car's module and chassis items in the panel, a module's storage as its
//! fourth container, and MoveItem in and out of them (`vehicle::modular_car::edit`).

use bevy_ecs::prelude::*;
use rsf_io::garage;

use super::{CarLift, host::with_lift, occupant};
use crate::base::flags::{self, RESERVED9};
use crate::entity::Networkable;
use crate::entity::bounds::{distance, eyes_position};
use crate::entity::inventory::{PlayerInventory, server_update};
use crate::entity::net_cached::with_query;
use crate::item::Item;
use crate::loot::component_take::take_out;
use crate::loot::panel::{self, Looting, mark_dirty};
use crate::loot::player_loot::{LootRef, add_container, send_immediate};
use crate::vehicle::modular_car::edit;

/// Behind the lift's own inventory, the modules and the chassis.
const MODULE_STORAGE: usize = 3;
/// `ItemMoveModifier.Alt`.
const MODIFIER_ALT: i32 = 1;

pub fn is_lift(world: &World, e: Entity) -> bool {
    world.get::<CarLift>(e).is_some()
}

/// port: ModularCarGarage.CanBeLooted — an unpowered lift ends the session; any other entity answers `true`.
#[crate::probe::hit]
pub fn can_be_looted(world: &World, e: Entity) -> bool {
    !is_lift(world, e) || flags::has(world, e, flags::ON)
}

/// `carOccupant`, once fully spawned (HasOccupant).
pub fn car_on(world: &World, lift: Entity) -> Option<Entity> {
    occupant(world, world.get::<CarLift>(lift)?)
}

/// `carOccupant`, spawned or not.
pub fn car_occupant(world: &World, lift: Entity) -> Option<Entity> {
    super::car_occupant(world, world.get::<CarLift>(lift)?)
}

pub fn refresh_lift_state(world: &mut World, lift: Entity) {
    with_lift(world, lift, |io, env, id, g| garage::refresh_lift_state(io, env, id, g, false));
}

pub fn set_entering_keycode(world: &mut World, lift: Entity, on: bool) {
    with_lift(world, lift, |io, _, id, _| garage::set_entering_keycode(io, id, on));
}

/// port: ModularCarGarage.PlayerOpenLoot
#[crate::probe::port(this = lift)]
pub fn player_open_loot(world: &mut World, player: Entity, lift: Entity) -> bool {
    set_entering_keycode(world, lift, false);
    if !crate::loot::container_io::player_open_loot(world, player, lift) {
        return false;
    }
    if world.get::<CarLift>(lift).is_some_and(|l| l.garage.has_editable_occupant)
        && let Some(car) = car_on(world, lift)
    {
        add_container(world, player, LootRef::Modular(car, false));
        add_container(world, player, LootRef::Modular(car, true));
        send_immediate(world, player);
    }
    if let Some(mut l) = world.get_mut::<CarLift>(lift)
        && !l.looting.contains(&player)
    {
        l.looting.push(player);
    }
    refresh_lift_state(world, lift);
    true
}

/// port: ModularCarGarage.PlayerStoppedLooting — past the base's `Open` off; typing a keycode keeps the lift up.
#[crate::probe::hit(vector = super::vector::player_stopped_looting)]
pub fn player_stopped_looting(world: &mut World, lift: Entity, player: Entity) {
    if !is_lift(world, lift) || flags::has(world, lift, RESERVED9) {
        return;
    }
    if let Some(mut l) = world.get_mut::<CarLift>(lift) {
        l.looting.retain(|&p| p != player);
    }
    refresh_lift_state(world, lift);
}

/// port: ModularCarGarage.RefreshLoot
#[crate::probe::hit]
pub fn refresh_loot(world: &mut World, lift: Entity) {
    let looting = world.get::<CarLift>(lift).map(|l| l.looting.clone()).unwrap_or_default();
    for p in looting {
        if world.get::<Networkable>(p).is_some() {
            panel::clear(world, p);
            player_open_loot(world, p, lift);
        }
    }
}

/// `player` loots `lift` (`IsLooting()`, `entitySource == this`).
fn loots(world: &World, player: Entity, lift: Entity) -> bool {
    world.get::<Looting>(player).is_some_and(|l| l.source == Some(lift) && !l.containers.is_empty())
}

/// port: PlayerLoot.RemoveContainerAt
#[crate::probe::hit]
fn remove_container_at(world: &mut World, player: Entity, index: usize) -> bool {
    let Some(mut l) = world.get_mut::<Looting>(player).filter(|l| index < l.containers.len()) else { return false };
    l.containers.remove(index);
    true
}

/// `VehicleModuleStorage.GetContainer` (its one storage child) or a camper's.
fn module_storage(world: &mut World, module: Entity) -> Option<Entity> {
    use crate::vehicle::camper_loot;
    if camper_loot::is_camper(world, module) {
        return camper_loot::get_container(world, module);
    }
    let stores = crate::deployable::ctx::is(world, module, "VehicleModuleStorage");
    let kids = if stores { crate::children::children_of(world, module) } else { Vec::new() };
    kids.into_iter().find(|&k| world.get::<crate::loot::LootInventory>(k).is_some())
}

/// port: ModularCarGarage.TryGetModuleForItem
#[crate::probe::port(this = lift, vector = super::vector::module_for_item)]
pub fn try_get_module_for_item(world: &World, lift: Entity, item: &Item) -> Option<Entity> {
    edit::get_module_for_item(world, car_on(world, lift)?, item)
}

/// port: ModularCarGarage.RPC_SelectedLootItem
#[crate::probe::port(this = lift, vector = super::vector::selected)]
pub fn selected(world: &mut World, player: Entity, lift: Entity, uid: u64) {
    if !loots(world, player, lift) {
        return;
    }
    let Some(car) = car_on(world, lift) else { return };
    let Some(item) = edit::get_vehicle_item(world, car, uid) else { return };
    let mut changed = remove_container_at(world, player, MODULE_STORAGE);
    if let Some(module) = try_get_module_for_item(world, lift, &item)
        && let Some(storage) = module_storage(world, module)
    {
        add_container(world, player, LootRef::Inventory(storage));
        changed = true;
    }
    if changed {
        send_immediate(world, player);
    }
}

/// port: ModularCarGarage.RPC_DeselectedLootItem
#[crate::probe::port(this = lift)]
pub fn deselected(world: &mut World, player: Entity, lift: Entity) {
    if loots(world, player, lift) && remove_container_at(world, player, MODULE_STORAGE) {
        send_immediate(world, player);
    }
}

/// `Item.MarkDirty` of one of the car's items → its container's `onDirty` → each looter's `PlayerLoot.MarkDirty`.
/// TODO(exact): several looters go in the order they opened the panel.
pub(super) fn mark_editors(world: &mut World, car: Entity) {
    let looters: Vec<Entity> = with_query::<Entity, With<Looting>, _>(world, |q, w| q.iter(w).collect());
    let editors: Vec<Entity> = looters.into_iter().filter(|&p| edited_car(world, p) == Some(car)).collect();
    for p in editors {
        mark_dirty(world, p);
    }
}

/// The car whose items `player`'s panel shows.
fn edited_car(world: &World, player: Entity) -> Option<Entity> {
    world.get::<Looting>(player)?.containers.iter().find_map(|c| if let LootRef::Modular(car, _) = *c { Some(car) } else { None })
}

/// `PlayerInventory.MoveItem` of an item of the car's own (`find` in the panel's containers): to the player's
/// `container`, or another socket. `false`: not such an item.
/// TODO(exact): a module dropped on an occupied player slot isn't swapped, `ItemCmd` "drop" doesn't reach it.
pub fn move_from(world: &mut World, player: Entity, lift: Entity, uid: u64, container: u64, slot: i32, amount: i32) -> bool {
    let Some(car) = edited_car(world, player) else { return false };
    let Some(item) = edit::get_vehicle_item(world, car, uid) else { return false };
    if let Err(reason) = edit::can_move_from(world, car, &item) {
        crate::building::errors::show_toast_overlay(world, player, reason, true, &[]);
        return true;
    }
    if edit::container(world, car, false).is_some_and(|c| c.uid == container) {
        if slot != item.position
            && let Some(socket) = edit::module_can_be_added(world, car, &item, slot)
            && let Some(item) = edit::module_item_removed(world, car, uid)
        {
            edit::module_item_added(world, car, item, socket);
            mark_dirty(world, player);
        }
        return true;
    }
    take_out(world, player, lift, item, container, slot, amount, |world, _| {
        edit::module_item_removed(world, car, uid);
    })
}

/// `PlayerInventory.MoveItem` of the player's item `uid` onto the car in the panel: `container` its modules', or 0
/// (each looted container in turn). `false`: the caller's own path.
pub fn move_to(world: &mut World, player: Entity, container: u64, uid: u64, slot: i32, modifier: i32) -> bool {
    let Some(lift) = world.get::<Looting>(player).and_then(|l| l.source).filter(|&s| is_lift(world, s)) else { return false };
    let any = container == 0 && modifier & MODIFIER_ALT == 0;
    let car = edited_car(world, player);
    let of = |chassis| car.and_then(|c| edit::container(world, c, chassis)).is_some_and(|c| c.uid == container);
    let (modules, chassis) = (of(false), of(true));
    if !any && !modules && !chassis {
        return false;
    }
    if distance(world, lift, eyes_position(world, player)) > 3.0 {
        panel::clear(world, player);
        return true;
    }
    let item = world.get::<PlayerInventory>(player).and_then(|i| i.containers.item(uid)).cloned();
    let (Some(item), Some(car), false) = (item, car, chassis) else { return true };
    if let Some(socket) = edit::module_can_be_added(world, car, &item, if any { -1 } else { slot }) {
        add(world, player, car, item, socket);
    } else if any
        && let Some(LootRef::Inventory(storage)) = world.get::<Looting>(player).and_then(|l| l.containers.get(MODULE_STORAGE).copied())
    {
        crate::loot::deposit::move_to_loot(world, player, storage, 0, uid, -1, item.amount);
    }
    true
}

fn add(world: &mut World, player: Entity, car: Entity, item: Item, socket: i32) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return };
    let Some((c, _)) = inv.containers.find(item.uid) else { return };
    let _: Option<Item> = inv.containers.0[c].remove(item.uid);
    edit::module_item_added(world, car, item, socket);
    mark_dirty(world, player);
    server_update(world, player);
}

/// The looted module storage that holds `uid` (`PlayerLoot.FindItem`), when the panel shows one.
pub fn storage_with(world: &World, player: Entity, uid: u64) -> Option<Entity> {
    let l = world.get::<Looting>(player)?;
    let LootRef::Inventory(e) = *l.containers.get(MODULE_STORAGE)? else { return None };
    let mut c = world.get::<crate::loot::LootInventory>(e)?.0.clone();
    crate::loot::nested::holder_mut(&mut c, uid).is_some().then_some(e)
}
