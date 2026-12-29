//! `RentableShopVendingMachine`: what it overrides of its base machine, its owner's and customers' commands (the base
//! ones under looser distance guards), and the shop's two ways to its panels.

use bevy_ecs::prelude::*;

use super::break_in::is_intruder;
use super::{open, vars};
use crate::base::flags::RESERVED12;
use crate::children::parent_of;
use crate::clocks::refrigeration;
use crate::deployable::ctx::{self, Rpc};
use crate::deployable::display::{vending, vending_admin};
use crate::entity::rpc_server::RpcError;
use crate::loot::LootInventory;
use crate::truth::{ItemDefinitions, Prefabs};

pub const CLASS: &str = "RentableShopVendingMachine";

pub fn is_shop_machine(world: &World, vm: Entity) -> bool {
    ctx::is(world, vm, CLASS)
}

/// port: RentableShopVendingMachine.get_ParentRentableShop
#[crate::probe::hit]
fn parent_rentable_shop(world: &World, vm: Entity) -> Option<Entity> {
    parent_of(world, vm).filter(|&p| ctx::is(world, p, super::CLASS))
}

/// port: RentableShopVendingMachine.CanPlayerAdmin
#[crate::probe::hit]
pub fn can_player_admin(world: &World, vm: Entity, player: Entity) -> bool {
    parent_rentable_shop(world, vm).is_some_and(|shop| open::is_owner(world, shop, player))
}

/// `BannedItemsList.Items`' ids; empty without a list.
fn banned_items(world: &World, vm: Entity) -> Vec<i32> {
    let list = ctx::prefab(world, vm).and_then(|p| p.io.as_ref()?.get("BannedItemsList")?.as_str());
    let items = list.and_then(|l| world.resource::<Prefabs>().scriptables.get(l)?.get("Items")?.as_array());
    let defs = world.resource::<ItemDefinitions>();
    items.into_iter().flatten().filter_map(|i| Some(defs.by_name(i.as_str()?.strip_prefix("item:")?)?.itemid)).collect()
}

/// port: RentableShopVendingMachine.ServerInit — after the base's: `SetBlacklist`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, vm: Entity) {
    let banned = banned_items(world, vm);
    if let Some(mut inv) = world.get_mut::<LootInventory>(vm)
        && !banned.is_empty()
    {
        inv.0.blacklist = banned;
    }
}

/// port: RentableShopVendingMachine.RPC_Broadcast — empty: a rented shop has no switch for its map marker.
#[crate::probe::hit]
pub fn broadcast(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: RentableShopVendingMachine.RPC_AddSellOrderRelaxedDistance
#[crate::probe::hit]
pub fn add_sell_order(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    vending_admin::add_sell_order(world, rpc)
}

/// port: RentableShopVendingMachine.RPC_UpdateShopNameDistanceCheckOnly
#[crate::probe::hit]
pub fn update_shop_name(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    vending_admin::update_shop_name(world, rpc)
}

/// port: RentableShopVendingMachine.RPC_BuyItem
#[crate::probe::hit]
pub fn buy_item(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    vending::buy_item(world, rpc)
}

/// port: RentableShopVendingMachine.RPC_RequestLongTermData
#[crate::probe::hit]
pub fn request_long_term_data(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    vending_admin::request_long_term_data(world, rpc)
}

/// port: RentableShopVendingMachine.RPC_RequestPurchaseData
#[crate::probe::hit]
pub fn request_purchase_data(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    vending_admin::request_purchase_data(world, rpc)
}

/// port: RentableShopVendingMachine.RPC_DeleteSellOrderDistanceCheckOnly
#[crate::probe::hit]
pub fn delete_sell_order(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    vending_admin::delete_sell_order(world, rpc)
}

/// port: RentableShopVendingMachine.RPC_DeleteAllSellOrdersDistanceCheckOnly
#[crate::probe::hit]
pub fn delete_all_sell_orders(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    vending_admin::delete_all_sell_orders(world, rpc)
}

/// `GetParentEntity() is RentableShop shop && shop.IsIntruder(player)`
fn broken_into_by(world: &World, vm: Entity, player: Entity) -> bool {
    parent_rentable_shop(world, vm).is_some_and(|shop| is_intruder(world, shop, ctx::userid(world, player)))
}

/// port: RentableShopVendingMachine.CanOpenLootPanel
#[crate::probe::hit]
pub fn can_open_loot_panel(world: &mut World, vm: Entity, player: Entity, panel_name: &str) -> bool {
    broken_into_by(world, vm, player) || vending::can_open_loot_panel(world, vm, player, panel_name)
}

/// port: RentableShopVendingMachine.CanMoveFrom — an intruder's pass; false: the base decides.
#[crate::probe::hit]
pub fn can_move_from(world: &World, vm: Entity, player: Entity) -> bool {
    broken_into_by(world, vm, player)
}

/// port: RentableShopVendingMachine.GetSpoilMultiplier
#[crate::probe::hit]
pub fn get_spoil_multiplier(world: &World, vm: Entity) -> f32 {
    if crate::io::recycler_config::enabled(world) && ctx::has(world, vm, RESERVED12) {
        return refrigeration::powered_rate(world, vm);
    }
    refrigeration::by_power(world, vm)
}

/// port: RentableShop.Server_OpenStoreInventory
#[crate::probe::hit]
pub fn open_store_inventory(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let user = ctx::userid(world, rpc.player);
    if user != vars::owner(world, rpc.target) && !is_intruder(world, rpc.target, user) {
        rpc.reject("neither the owner nor an intruder");
        return Ok(());
    }
    if let Some(vm) = vars::machine(world, rpc.target) {
        vending::open_inventory(world, vm, rpc.player);
    }
    Ok(())
}

/// port: RentableShop.Server_OpenVendingAdmin
#[crate::probe::hit]
pub fn open_vending_admin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    match vars::machine(world, rpc.target) {
        Some(vm) => vending::open_admin(world, vm, rpc.player),
        None => Ok(()),
    }
}
