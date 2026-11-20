//! `VendingMachine` owner RPCs (`CanPlayerAdmin`: standing behind it): sell orders, broadcast
//! (the map marker), skin mode, the shop name, the stats panels (`rsf_deploy::vending::history`).

use crate::base::flags::{RESERVED4, RESERVED9};
use bevy_ecs::prelude::*;
use rsf_deploy::vending as vend;
use rsf_deploy::vending::history as hist;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{VendingMachineLongTermStats, VendingMachinePurchaseHistoryMessage};

use super::vending::{Vending, can_player_admin, clear_pending_order, send_sell_orders};
use super::vending_env::with_machine;
use super::vending_save::{get_entries_proto, get_entries_proto_small};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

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
    let minutes = r.i32().or_kick(rpc)?;
    let proto = get_proto(world, rpc.target, category, minutes).ok_or_else(|| rpc.err())?;
    let mut args = Args::new().i32(category);
    args.0.extend(proto.to_bytes().unwrap_or_default());
    ctx::rpc_player(world, rpc.target, rpc.player, "CL_ReceivePurchaseData", args);
    Ok(())
}

/// `purchaseHistory`, `uniqueCustomers` and `Epoch.Current`.
fn history(world: &World, vm: Entity) -> (vend::History, i32) {
    let h = world.get::<Vending>(vm).and_then(|v| v.m.history.clone()).unwrap_or_default();
    (h, crate::persist::epoch_now(world) as i32)
}

/// port: VendingMachine.GetProto — `minutes` 0 means 999999; `None` where a sum overflows.
#[crate::probe::hit]
fn get_proto(world: &World, vm: Entity, category: i32, minutes: i32) -> Option<VendingMachinePurchaseHistoryMessage> {
    let ((h, _), now) = history(world, vm);
    let seconds = if minutes == 0 { 999_999 } else { minutes }.wrapping_mul(60);
    let mut msg = VendingMachinePurchaseHistoryMessage::default();
    match category {
        hist::HISTORY => msg.transactions = get_entries_proto(&hist::get_recent_purchases(&h, now, seconds)),
        hist::BEST_SOLD => msg.small_transactions = get_entries_proto_small(&hist::get_best_sold_items(&h, now, seconds)?),
        hist::MOST_REVENUE => msg.small_transactions = get_entries_proto_small(&hist::get_most_revenue_generating_items(&h, now, seconds)?),
        _ => {}
    }
    Some(msg)
}

/// port: VendingMachine.SV_RequestLongTermData — `CL_ReceiveLongTermData(stats)` over the last day.
#[crate::probe::hit]
pub fn request_long_term_data(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_player_admin(world, rpc.target, rpc.player) {
        return Ok(());
    }
    let ((h, customers), now) = history(world, rpc.target);
    let stats = VendingMachineLongTermStats {
        number_of_purchases: h.len() as i32,
        best_sales_hour: hist::get_peak_sale_hour_timestamp(&h, now, 86_400).ok_or_else(|| rpc.err())?,
        unique_customers: customers.len() as i32,
        repeat_customers: hist::get_repeat_customers(&customers),
        best_customer: hist::get_best_customer(&customers),
    };
    ctx::rpc_player(world, rpc.target, rpc.player, "CL_ReceiveLongTermData", Args(stats.to_bytes().unwrap_or_default()));
    Ok(())
}

/// port: VendingMachine.RPC_AddSellOrder → AddSellOrder — at most 7 orders (error toast);
/// skins only in skin mode; the rest is `rsf_deploy::vending::add_sell_order`.
#[crate::probe::hit]
pub fn add_sell_order(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let vm = rpc.target;
    if !can_player_admin(world, vm, rpc.player) {
        return Ok(());
    }
    if world.get::<Vending>(vm).is_some_and(|v| v.m.orders.len() >= MAX_SELL_ORDERS) {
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
    with_machine(world, vm, |env, m| vend::add_sell_order(env, m, sell_id, sell_amount, cost_id, cost_amount, bp, sell_skin, cost_skin));
    Ok(())
}

/// `ClearPendingOrder`, `RefreshSellOrderStockLevel`, `UpdateMapMarker` after an order change.
fn orders_changed(world: &mut World, vm: Entity) {
    with_machine(world, vm, |env, m| {
        vend::clear_pending_order(env, m);
        vend::refresh_sell_order_stock_level(env, m, None);
        vend::update_map_marker(env, m, false);
    });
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
        && (i as usize) < v.m.orders.len()
    {
        v.m.orders.remove(i as usize);
    }
    orders_changed(world, vm);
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
        v.m.orders.clear();
    }
    orders_changed(world, vm);
    send_sell_orders(world, vm, rpc.player);
    Ok(())
}

/// port: VendingMachine.RPC_MoveSellOrder — only a valid move clears the pending order and
/// resends the orders.
#[crate::probe::hit]
pub fn move_sell_order(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let vm = rpc.target;
    if !can_player_admin(world, vm, rpc.player) {
        return Ok(());
    }
    let mut r = rpc.read();
    let (from, to) = (r.i32().or_kick(rpc)?, r.i32().or_kick(rpc)?);
    let n = world.get::<Vending>(vm).map_or(0, |v| v.m.orders.len()) as i32;
    if from < 0 || from >= n || to < 0 || to >= n || from == to {
        return Ok(());
    }
    if let Some(mut v) = world.get_mut::<Vending>(vm) {
        let o = v.m.orders.remove(from as usize);
        v.m.orders.insert(to as usize, o);
    }
    clear_pending_order(world, vm);
    send_sell_orders(world, vm, rpc.player);
    Ok(())
}

/// port: VendingMachine.RPC_Broadcast — `Reserved4` (SendNetworkUpdate), `UpdateMapMarker`.
#[crate::probe::hit]
pub fn broadcast(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    if can_player_admin(world, rpc.target, rpc.player) {
        with_machine(world, rpc.target, |env, m| {
            m.set(RESERVED4, on);
            vend::update_map_marker(env, m, false);
        });
        crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnToggleVendingBroadcast, rpc.target, rpc.player);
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
        if crate::plugins::interact_hooks::text(world, rsf_plugins::Hook::OnVendingShopRename, rpc.target, rpc.player, &name) {
            return Ok(());
        }
        let by = ctx::userid(world, rpc.player);
        if let Some(mut v) = world.get_mut::<Vending>(rpc.target) {
            v.m.shop_name = name;
            v.name_last_edited_by = by;
        }
        with_machine(world, rpc.target, |env, m| vend::update_map_marker(env, m, false));
    }
    ctx::update(world, rpc.target);
    Ok(())
}
