//! Vending vectors: the machine (and its buyer, marker) from `pre`, the port run, the machine's
//! orders, inventory, sales data, refill times, pending order and flags, the buyer's containers and
//! the marker's fields after. Node ↔ model: `vending_node`.

use std::collections::HashSet;

use rsf_vectors::Vector;
use rsf_vectors::check::Observed;
use serde_json::Value;

use super::oracle::UNRECORDED;
use super::vending_env::{PRE_SPAWN, VendOracle};
use super::vending_node::{machine_of, write_machine};
use crate::env::Ret;
use crate::vending::{self as vm, Marker};

const KNOWN: [&str; 23] = [
    "VendingMachine.RefreshSellOrderStockLevel", "VendingMachine.OutOfStock", "VendingMachine.CanSellOrBuyItem",
    "VendingMachine.AddSellOrder", "VendingMachine.DoTransaction", "VendingMachine.UpdateEmptyFlag",
    "VendingMachine.ClearPendingOrder", "VendingMachine.FullUpdate", "VendingMachine.UpdateMapMarker",
    "VendingMachine.IsBroadcasting", "NPCVendingMachine.Refill", "NPCVendingMachine.GetMaxStock",
    "NPCVendingMachine.InstallFromVendingOrders", "NPCVendingMachine.AddItemForSale", "NPCVendingMachine.GetDiscountForSlot",
    "NPCVendingMachine.GetReceivedQuantityMultiplier", "NPCVendingMachine.CheckSalesDataLength", "NPCVendingMachine.HourCheck",
    "NPCVendingMachine.RecordSale", "NPCVendingMachine.GetBPState", "VendingMachineMapMarker.SetVendingMachine",
    "VendingMachineMapMarker.TryUpdatePosition", "VendingMachine.GetTotalPriceForOrder",
];

pub fn run(v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
    if !KNOWN.contains(&v.f.as_str()) {
        return None;
    }
    Some(check(v, probed))
}

fn check(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let mut env = VendOracle::new(v, probed);
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(&mut env, v)));
    let out = run.unwrap_or_else(|e| match e.downcast_ref::<String>() {
        Some(m) if m.starts_with(UNRECORDED) => Err(m.clone()),
        _ => std::panic::resume_unwind(e),
    })?;
    Ok(out)
}

fn i32_arg(v: &Vector, k: &str) -> Result<i32, String> {
    v.args.get(k).and_then(Value::as_i64).map(|x| x as i32).ok_or_else(|| format!("arg {k}"))
}

fn bool_arg(v: &Vector, k: &str) -> Result<bool, String> {
    v.args.get(k).and_then(Value::as_bool).ok_or_else(|| format!("arg {k}"))
}

/// The item a refresh is filtered to: the probe records `itemDef` as null, but only `AddSellOrder`
/// filters (the new last order's item), the only point where that order's
/// `receivedQuantityMultiplier` is still the proto default 0 (the refresh sets it last).
fn refresh_filter(m: &vm::Machine) -> Option<i32> {
    m.orders.last().filter(|o| o.received_quantity_multiplier.to_bits() == 0).map(|o| o.item_to_sell_id)
}

/// `forOrder` of a pricing call for `slot`: the slot-th order the refresh visits.
fn order_of_slot(m: &vm::Machine, slot: i32) -> usize {
    let f = refresh_filter(m);
    let visited = (0..m.orders.len()).filter(|&i| f.is_none_or(|id| m.orders[i].item_to_sell_id == id));
    visited.into_iter().nth(slot.max(0) as usize).unwrap_or(m.orders.len())
}

fn call(env: &mut VendOracle, v: &Vector) -> Result<Observed, String> {
    if v.f == "VendingMachine.GetTotalPriceForOrder" {
        let (Ok(a), Some(m)) = (i32_arg(v, "currencyAmountPerItem"), v.args.get("multiplier").and_then(rsf_vectors::format::f32_of)) else {
            return Err("SellOrder overload: args not recorded".into());
        };
        let ret = vm::get_total_price_for_order(env, a, m).ret();
        return Ok(Observed { ret, calls: std::mem::take(&mut env.o.trace.calls), ..Default::default() });
    }
    if v.f.starts_with("VendingMachineMapMarker.") {
        return marker(env, v, v.ent.unwrap_or(PRE_SPAWN));
    }
    let id = v.ent.ok_or("no this id")?;
    let this = v.this().ok_or("no this node")?;
    let mut m = machine_of(this, v, &mut env.bags)?;
    for n in &v.pre.nodes {
        if n.ty == "BasePlayer" {
            env.bags.read(n, "inventory.containerMain", 24)?;
            env.bags.read(n, "inventory.containerBelt", 6)?;
        }
    }
    let elapsed = || -> Result<f32, String> {
        let t = v.pre.time().ok_or("clock")?;
        let at = this.v.get("lastHourCheck.time").and_then(rsf_vectors::format::f32_of).ok_or("lastHourCheck not recorded")?;
        Ok(t - at)
    };
    let ret = match v.f.as_str() {
        "VendingMachine.RefreshSellOrderStockLevel" => {
            let f = refresh_filter(&m);
            vm::refresh_sell_order_stock_level(env, &mut m, f);
            None
        }
        "VendingMachine.OutOfStock" => vm::out_of_stock(env, &m).ret(),
        "VendingMachine.CanSellOrBuyItem" => vm::can_sell_or_buy_item(env, &m, i32_arg(v, "itemToSellID")?, i32_arg(v, "currencyID")?).ret(),
        "VendingMachine.AddSellOrder" => {
            let u = |k: &str| v.args.get(k).and_then(Value::as_u64).ok_or_else(|| format!("arg {k}"));
            vm::add_sell_order(env, &mut m, i32_arg(v, "itemToSellID")?, i32_arg(v, "itemToSellAmount")?, i32_arg(v, "currencyToUseID")?,
                i32_arg(v, "currencyAmount")?, i32_arg(v, "bpState")? as u8, u("sellSkinId")?, u("costSkinId")?);
            None
        }
        "VendingMachine.DoTransaction" => {
            let buyer = v.args.get("buyer").and_then(Value::as_u64).ok_or("arg buyer")?;
            vm::do_transaction(env, &mut m, buyer, i32_arg(v, "sellOrderId")?, i32_arg(v, "numberOfTransactions")?).ret()
        }
        "VendingMachine.UpdateEmptyFlag" => {
            vm::update_empty_flag(env, &mut m);
            None
        }
        "VendingMachine.ClearPendingOrder" => {
            vm::clear_pending_order(env, &mut m);
            None
        }
        "VendingMachine.FullUpdate" => {
            vm::full_update(env, &mut m);
            None
        }
        "VendingMachine.UpdateMapMarker" => {
            vm::update_map_marker(env, &mut m, bool_arg(v, "updatePosition")?);
            None
        }
        "VendingMachine.IsBroadcasting" => vm::is_broadcasting(env, &m).ret(),
        "NPCVendingMachine.Refill" => {
            vm::refill(env, &mut m);
            None
        }
        "NPCVendingMachine.GetMaxStock" => vm::get_max_stock(env, &m, i32_arg(v, "orderMaxStock")?).ret(),
        "NPCVendingMachine.InstallFromVendingOrders" => {
            vm::install_from_vending_orders(env, &mut m);
            None
        }
        "NPCVendingMachine.AddItemForSale" => {
            vm::add_item_for_sale(env, &mut m, i32_arg(v, "itemID")?, i32_arg(v, "amountToSell")?, i32_arg(v, "currencyID")?,
                i32_arg(v, "currencyPerTransaction")?, i32_arg(v, "bpState")? as u8, i32_arg(v, "maxStock")?);
            None
        }
        "NPCVendingMachine.GetDiscountForSlot" => {
            let slot = i32_arg(v, "sellOrderSlot")?;
            let order = order_of_slot(&m, slot);
            vm::get_discount_for_slot(env, &mut m, slot, order).ret()
        }
        "NPCVendingMachine.GetReceivedQuantityMultiplier" => {
            let slot = i32_arg(v, "sellOrderSlot")?;
            let order = order_of_slot(&m, slot);
            vm::get_received_quantity_multiplier(env, &mut m, slot, order).ret()
        }
        "NPCVendingMachine.CheckSalesDataLength" => {
            vm::check_sales_data_length(env, &mut m, bool_arg(v, "reset")?);
            None
        }
        "NPCVendingMachine.HourCheck" => {
            let e = elapsed()?;
            vm::hour_check(env, &mut m, e);
            None
        }
        "NPCVendingMachine.RecordSale" => {
            vm::record_sale(env, &mut m, i32_arg(v, "index")?, i32_arg(v, "countReceived")?, i32_arg(v, "currencyUsed")?);
            None
        }
        "NPCVendingMachine.GetBPState" => vm::get_bp_state(env, &m, bool_arg(v, "sellItemAsBP")?, bool_arg(v, "currencyItemAsBP")?).ret(),
        f => return Err(format!("not ported: {f}")),
    };
    let hour = v.f == "NPCVendingMachine.HourCheck" && m.npc.as_ref().is_some_and(|n| !n.bypass_dynamic_pricing && n.cfg.enabled);
    Ok(write_machine(env, v, &m, ret, hour))
}

/// The marker vectors: its own node only.
fn marker(env: &mut VendOracle, v: &Vector, id: u64) -> Result<Observed, String> {
    use crate::vending::MarkerEnv;
    let mut mk: Marker = env.get_marker(id).ok_or("no marker node")?;
    if v.f.ends_with("SetVendingMachine") {
        let vmid = v.args.get("vm").and_then(Value::as_u64).ok_or("arg vm")?;
        let name = v.args.get("shopName").and_then(Value::as_str).ok_or("arg shopName")?.to_owned();
        vm::set_vending_machine(env, &mut mk, vmid, &name, true);
    } else {
        let parented = false;
        if vm::try_update_position(parented) {
            return Err("parented machine: position tick is the engine's".into());
        }
    }
    let mut o = Observed { calls: std::mem::take(&mut env.o.trace.calls), ..Default::default() };
    let mut f = serde_json::Map::new();
    f.insert("flags".into(), Value::from(mk.flags));
    f.insert("markerShopName".into(), Value::from(mk.shop_name.clone()));
    f.insert("server_vendingMachine".into(), Value::from(mk.vm.unwrap_or(0)));
    if id == PRE_SPAWN {
        o.this_node = Some(f);
        return Ok(o);
    }
    o.nodes.insert(id, f);
    if let Some(s) = env.inv.get(&id) {
        o.inv.insert(id, s.iter().cloned().collect());
    }
    Ok(o)
}
