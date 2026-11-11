//! `VendingMachine` owner RPCs (`CanPlayerAdmin`: standing behind it): sell orders, broadcast,
//! skin mode, the shop name, the stats panels. No purchase history is kept (`DoTransaction` is
//! not ported), so the stats are always empty; the map marker is not spawned.

use crate::base::flags::{RESERVED4, RESERVED9};
use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{VendingMachineLongTermStats, VendingMachinePurchaseHistoryMessage,
    VendingMachineSellOrder};

use super::vending::{Vending, can_player_admin, clear_pending_order, send_sell_orders};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::truth::ItemDefinitions;

/// `VendingMachine.RPC_AddSellOrder`'s cap.
const MAX_SELL_ORDERS: usize = 7;

/// port: VendingMachine.SV_RequestPurchaseData — `CL_ReceivePurchaseData(category, history)`.
#[crate::probe::hit]
pub fn request_purchase_data(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_player_admin(world, rpc.target, rpc.player) {
        return Ok(());
    }
    let mut r = rpc.read();
    let category = r.i32().or_kick(rpc)?;
    let _minutes = r.i32().or_kick(rpc)?;
    let proto = VendingMachinePurchaseHistoryMessage::default().to_bytes().unwrap_or_default();
    let mut args = Args::new().i32(category);
    args.0.extend(proto);
    ctx::rpc_player(world, rpc.target, rpc.player, "CL_ReceivePurchaseData", args);
    Ok(())
}

/// port: VendingMachine.SV_RequestLongTermData — `CL_ReceiveLongTermData(stats)`.
#[crate::probe::hit]
pub fn request_long_term_data(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_player_admin(world, rpc.target, rpc.player) {
        let proto = VendingMachineLongTermStats::default().to_bytes().unwrap_or_default();
        ctx::rpc_player(world, rpc.target, rpc.player, "CL_ReceiveLongTermData", Args(proto));
    }
    Ok(())
}

/// port: VendingMachine.RPC_AddSellOrder → AddSellOrder — at most 7 orders (error toast);
/// skins only in skin mode; both items must exist; amounts clamped; `ClearPendingOrder`,
/// `SendNetworkUpdate`. Stock levels (`RefreshSellOrderStockLevel`) are not computed.
#[crate::probe::hit]
pub fn add_sell_order(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let vm = rpc.target;
    if !can_player_admin(world, vm, rpc.player) {
        return Ok(());
    }
    if world.get::<Vending>(vm).is_some_and(|v| v.orders.len() >= MAX_SELL_ORDERS) {
        ctx::toast(world, rpc.player, 5, "error_toomanysellorders", "Too many sell orders");
        return Ok(());
    }
    let mut r = rpc.read();
    let (sell_id, sell_amount) = (r.i32().or_kick(rpc)?, r.i32().or_kick(rpc)?);
    let (cost_id, cost_amount) = (r.i32().or_kick(rpc)?, r.i32().or_kick(rpc)?);
    let bp = r.u8().or_kick(rpc)?;
    let (mut sell_skin, mut cost_skin) = (r.u64().or_kick(rpc)?, r.u64().or_kick(rpc)?);
    if !ctx::has(world, vm, RESERVED9) {
        (sell_skin, cost_skin) = (0, 0);
    }
    let defs = world.resource::<ItemDefinitions>();
    let (Some(sell), Some(_)) = (defs.get(sell_id), defs.get(cost_id)) else {
        return Ok(());
    };
    let order = VendingMachineSellOrder {
        item_to_sell_id: sell_id,
        item_to_sell_amount: sell_amount.clamp(1, sell.stackable.max(1)),
        currency_id: cost_id,
        currency_amount_per_item: cost_amount.clamp(1, 10000),
        currency_is_bp: bp == 3 || bp == 2,
        item_to_sell_is_bp: bp == 3 || bp == 1,
        sell_skin_id: sell_skin,
        cost_skin_id: cost_skin,
        ..Default::default()
    };
    if let Some(mut v) = world.get_mut::<Vending>(vm) {
        v.orders.push(order);
    }
    clear_pending_order(world, vm);
    ctx::update(world, vm);
    Ok(())
}

/// port: VendingMachine.RPC_DeleteSellOrder
#[crate::probe::hit]
pub fn delete_sell_order(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let vm = rpc.target;
    if !can_player_admin(world, vm, rpc.player) {
        return Ok(());
    }
    let i = rpc.read().i32().or_kick(rpc)?;
    if let Some(mut v) = world.get_mut::<Vending>(vm)
        && i >= 0
        && (i as usize) < v.orders.len()
    {
        v.orders.remove(i as usize);
    }
    clear_pending_order(world, vm);
    send_sell_orders(world, vm, rpc.player);
    Ok(())
}

/// port: VendingMachine.RPC_DeleteAllSellOrders
#[crate::probe::hit]
pub fn delete_all_sell_orders(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let vm = rpc.target;
    if !can_player_admin(world, vm, rpc.player) {
        return Ok(());
    }
    if let Some(mut v) = world.get_mut::<Vending>(vm) {
        v.orders.clear();
    }
    clear_pending_order(world, vm);
    send_sell_orders(world, vm, rpc.player);
    Ok(())
}

/// port: VendingMachine.RPC_MoveSellOrder
#[crate::probe::hit]
pub fn move_sell_order(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let vm = rpc.target;
    if !can_player_admin(world, vm, rpc.player) {
        return Ok(());
    }
    let mut r = rpc.read();
    let (from, to) = (r.i32().or_kick(rpc)?, r.i32().or_kick(rpc)?);
    let n = world.get::<Vending>(vm).map_or(0, |v| v.orders.len()) as i32;
    if from < 0 || from >= n || to < 0 || to >= n || from == to {
        return Ok(());
    }
    if let Some(mut v) = world.get_mut::<Vending>(vm) {
        let o = v.orders.remove(from as usize);
        v.orders.insert(to as usize, o);
    }
    clear_pending_order(world, vm);
    send_sell_orders(world, vm, rpc.player);
    Ok(())
}

/// port: VendingMachine.RPC_Broadcast — `Reserved4` (SendNetworkUpdate).
#[crate::probe::hit]
pub fn broadcast(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    if can_player_admin(world, rpc.target, rpc.player) {
        ctx::set(world, rpc.target, RESERVED4, on);
    }
    Ok(())
}

/// port: VendingMachine.RPC_SetSkinMode — `Reserved9` (local) and `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn set_skin_mode(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_player_admin(world, rpc.target, rpc.player) {
        let on = rpc.read().bool().or_kick(rpc)?;
        ctx::set_local(world, rpc.target, RESERVED9, on);
        ctx::update(world, rpc.target);
    }
    Ok(())
}

/// port: VendingMachine.RPC_UpdateShopName — `String(32)`; `SendNetworkUpdate` either way.
#[crate::probe::hit]
pub fn update_shop_name(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let name = rpc.read().game_string(32).or_kick(rpc)?;
    if can_player_admin(world, rpc.target, rpc.player) {
        let by = ctx::userid(world, rpc.player);
        if let Some(mut v) = world.get_mut::<Vending>(rpc.target) {
            v.shop_name = name;
            v.name_last_edited_by = by;
        }
    }
    ctx::update(world, rpc.target);
    Ok(())
}
