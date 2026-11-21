//! Sell orders against the machine's inventory: which items sell (`GetItemsToSell`), the stock
//! level and display fields (`RefreshSellOrderStockLevel`), era checks, prices, `AddSellOrder`.

use rsf_vectors::format::f32_val;
use serde_json::Value;

use super::flags::{RESERVED1, RESERVED5};
use super::{BLUEPRINT_BASE, Machine, SCRAP, SellOrder, Stack, VendingEnv, marker, pending, pricing};
use crate::env::{traced, traced_on};

/// `Mathf.RoundToInt`: `Math.Round` on the double, ties to even.
pub(crate) fn round_to_int(f: f32) -> i32 {
    f64::from(f).round_ties_even() as i32
}

/// port: VendingMachine.GetTotalPriceForOrder(int, float) — a zero multiplier counts as 1.
pub fn get_total_price_for_order(env: &mut dyn VendingEnv, amount: i32, multiplier: f32) -> i32 {
    let args = [("currencyAmountPerItem", Value::from(amount)), ("multiplier", f32_val(multiplier))];
    traced_on(env, "VendingMachine.GetTotalPriceForOrder", None, &args, |_| scaled(amount, multiplier))
}

/// port: VendingMachine.GetTotalReceivedMerchandiseForOrder(int, float)
pub fn get_total_received_merchandise_for_order(env: &mut dyn VendingEnv, amount: i32, multiplier: f32) -> i32 {
    let args = [("merchAmountPerOrder", Value::from(amount)), ("multiplier", f32_val(multiplier))];
    traced_on(env, "VendingMachine.GetTotalReceivedMerchandiseForOrder", None, &args, |_| scaled(amount, multiplier))
}

fn scaled(amount: i32, multiplier: f32) -> i32 {
    let m = if multiplier != 0.0 { multiplier } else { 1.0 };
    round_to_int(amount as f32 * m).max(1)
}

/// port: VendingMachine.GetItemsToSell — indices into `stock`: blueprints of the item for a BP
/// order, else the item (with the order's skin, if any).
pub fn get_items_to_sell(order: &SellOrder, stock: &[Stack]) -> Vec<usize> {
    crate::env::mark("VendingMachine.GetItemsToSell");
    let hit = |s: &Stack| {
        if order.item_to_sell_is_bp {
            s.itemid == BLUEPRINT_BASE && s.blueprint_target == order.item_to_sell_id
        } else {
            s.itemid == order.item_to_sell_id && (order.sell_skin_id == 0 || s.skin == order.sell_skin_id)
        }
    };
    stock.iter().enumerate().filter(|(_, s)| hit(s)).map(|(i, _)| i).collect()
}

/// port: VendingMachine.CanSellOrBuyItem — the currency is checked first.
pub fn can_sell_or_buy_item(env: &mut dyn VendingEnv, m: &Machine, sell: i32, currency: i32) -> bool {
    let args = [("itemToSellID", Value::from(sell)), ("currencyID", Value::from(currency))];
    traced(env, "VendingMachine.CanSellOrBuyItem", m.id, &args, |env| {
        env.item_allowed(currency, m.restriction) && env.item_allowed(sell, m.restriction)
    })
}

/// port: VendingMachine.OutOfStock — true while any order has stock (vanilla's name is inverted;
/// `Reserved5` and the marker's `Busy` mean "in stock").
pub fn out_of_stock(env: &mut dyn VendingEnv, m: &Machine) -> bool {
    traced(env, "VendingMachine.OutOfStock", m.id, &[], |_| m.orders.iter().any(|o| o.in_stock > 0))
}

/// port: VendingMachine.RefreshSellOrderStockLevel — every order (or those selling `item`): stock
/// in whole orders, the first item's condition, genetics, attachments and magazine, the slot's
/// price and received-quantity multipliers; then `Reserved5` = [`out_of_stock`].
pub fn refresh_sell_order_stock_level(env: &mut dyn VendingEnv, m: &mut Machine, item: Option<i32>) {
    // the probe records an ItemDefinition argument as null
    let args = [("itemDef", Value::Null)];
    traced(env, "VendingMachine.RefreshSellOrderStockLevel", m.id, &args, |env| {
        let stock = env.stock(m.id);
        let mut slot = 0;
        for i in 0..m.orders.len() {
            if item.is_some_and(|id| id != m.orders[i].item_to_sell_id) {
                continue;
            }
            let items = get_items_to_sell(&m.orders[i], &stock);
            let o = &m.orders[i];
            let mut per = o.item_to_sell_amount;
            if o.item_to_sell_id == SCRAP && o.received_quantity_multiplier != 1.0 {
                per = get_total_price_for_order(env, per, o.received_quantity_multiplier);
            }
            let total: i32 = items.iter().map(|&j| stock[j].amount).sum();
            let o = &mut m.orders[i];
            // C# int division truncates toward zero, as Rust's
            o.in_stock = total / per;
            let (mut cond, mut cond_max, mut instance, mut slots, mut ammo_type, mut ammo) = (0.0, 0.0, 0, 0, 0, 0);
            let mut attachments = Vec::new();
            if let Some(&j) = items.first() {
                let s = &stock[j];
                if let Some(c) = s.condition {
                    (cond, cond_max) = (c.condition, c.max);
                }
                if let Some(g) = s.genetics {
                    instance = g;
                    o.in_stock = s.amount;
                }
                if let Some((ids, cap)) = &s.attachments {
                    attachments = ids.clone();
                    slots = *cap;
                }
                if let Some((n, t)) = s.magazine {
                    (ammo, ammo_type) = (n, t);
                }
            }
            o.ammo_type = ammo_type;
            o.ammo_count = ammo;
            o.item_condition = cond;
            o.item_condition_max = cond_max;
            o.instance_data = instance;
            o.attachments = Some(attachments);
            o.total_attachment_slots = slots;
            let price = pricing::get_discount_for_slot(env, m, slot, i);
            m.orders[i].price_multiplier = price;
            let received = pricing::get_received_quantity_multiplier(env, m, slot, i);
            m.orders[i].received_quantity_multiplier = received;
            slot += 1;
        }
        let any = out_of_stock(env, m);
        m.set(RESERVED5, any);
    })
}

/// port: VendingMachine.OnInventoryDirty — `FullUpdate` 0.2 s after the last change.
pub fn on_inventory_dirty(env: &mut dyn VendingEnv, m: u64) {
    crate::env::mark("VendingMachine.OnInventoryDirty");
    env.cancel_invoke(m, "FullUpdate");
    env.invoke(m, "FullUpdate", 0.2);
}

/// port: VendingMachine.FullUpdate
pub fn full_update(env: &mut dyn VendingEnv, m: &mut Machine) {
    traced(env, "VendingMachine.FullUpdate", m.id, &[], |env| {
        refresh_sell_order_stock_level(env, m, None);
        marker::update_map_marker(env, m, false);
        env.send_network_update(m.id);
    })
}

/// port: VendingMachine.UpdateEmptyFlag
pub fn update_empty_flag(env: &mut dyn VendingEnv, m: &mut Machine) {
    traced(env, "VendingMachine.UpdateEmptyFlag", m.id, &[], |env| {
        let empty = env.stock(m.id).is_empty();
        m.set(RESERVED1, empty);
    })
}

/// port: VendingMachine.AddSellOrder — both items must exist; price clamped to 1..=10000, amount
/// to the item's stack size; BP state 1 = item, 2 = currency, 3 = both.
#[allow(clippy::too_many_arguments)]
pub fn add_sell_order(env: &mut dyn VendingEnv, m: &mut Machine, sell: i32, amount: i32, currency: i32, price: i32, bp: u8, sell_skin: u64, cost_skin: u64) {
    let args = [
        ("itemToSellID", Value::from(sell)),
        ("itemToSellAmount", Value::from(amount)),
        ("currencyToUseID", Value::from(currency)),
        ("currencyAmount", Value::from(price)),
        ("bpState", Value::from(bp)),
        ("sellSkinId", Value::from(sell_skin)),
        ("costSkinId", Value::from(cost_skin)),
    ];
    traced(env, "VendingMachine.AddSellOrder", m.id, &args, |env| {
        let (Some(stack), Some(_)) = (env.stackable(sell), env.stackable(currency)) else { return };
        m.orders.push(SellOrder {
            item_to_sell_id: sell,
            item_to_sell_amount: amount.max(1).min(stack.max(1)),
            currency_id: currency,
            currency_amount_per_item: price.clamp(1, 10000),
            currency_is_bp: bp == 3 || bp == 2,
            item_to_sell_is_bp: bp == 3 || bp == 1,
            sell_skin_id: sell_skin,
            cost_skin_id: cost_skin,
            ..Default::default()
        });
        pending::clear_pending_order(env, m);
        refresh_sell_order_stock_level(env, m, Some(sell));
        marker::update_map_marker(env, m, false);
        env.send_network_update(m.id);
    })
}
