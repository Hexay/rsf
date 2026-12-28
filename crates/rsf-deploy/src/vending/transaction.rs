//! `DoTransaction`: a buyer's purchase of `n` orders — stock and price checks, which currency
//! stacks pay (split as needed), which stock stacks are handed over, stats and dynamic pricing.

use rsf_unity::cast::MonoClamp;
use serde_json::Value;

use super::{BLUEPRINT_BASE, Machine, SCRAP, Stack, VendingEnv, pricing, stock};
use crate::env::{traced, traced_on};

/// `VendingMachine.max_history`
const MAX_HISTORY: usize = 10_000;

/// `VendingMachine.PurchaseDetails`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PurchaseDetails {
    pub item_id: i32,
    pub amount: i32,
    pub price_id: i32,
    pub price: i32,
    pub timestamp: i32,
    pub item_is_bp: bool,
    pub price_is_bp: bool,
}

/// Whether a buyer's stack pays for `m`'s order `o`.
fn pays(m: &Machine, o: &super::SellOrder, s: &Stack) -> bool {
    (!o.currency_is_bp || s.blueprint_target == o.currency_id)
        && (o.cost_skin_id == 0 || s.skin == o.cost_skin_id)
        && s.condition.is_none_or(|c| c.condition / c.max >= 0.5 && c.max / c.def_max > 0.5)
        && s.volume <= m.max_currency_volume
}

/// port: VendingMachine.DoTransaction (`targetContainer`: `Machine::target`'s) — false
/// before anything moves when the index, distance (4 m), stock, era or currency fail.
pub fn do_transaction(env: &mut dyn VendingEnv, m: &mut Machine, buyer: u64, index: i32, transactions: i32) -> bool {
    let args = [("buyer", Value::from(buyer)), ("sellOrderId", Value::from(index)), ("numberOfTransactions", Value::from(transactions))];
    traced(env, "VendingMachine.DoTransaction", m.id, &args, |env| transact(env, m, buyer, index, transactions))
}

fn transact(env: &mut dyn VendingEnv, m: &mut Machine, buyer: u64, index: i32, transactions: i32) -> bool {
    let Some(o) = usize::try_from(index).ok().and_then(|i| m.orders.get(i)).cloned() else { return false };
    if m.target.is_none() && env.distance(buyer, m.id) > 4.0 {
        return false;
    }
    if let Some(answer) = env.on_transaction(m.id, buyer, index, transactions) {
        return answer;
    }
    let stock_list = env.stock(m.id);
    let items = stock::get_items_to_sell(&o, &stock_list);
    let Some(&first) = items.first() else { return false };
    let n = transactions.mono_clamp(1, if stock_list[first].condition.is_some() { 1 } else { 1_000_000 });
    let mut want = o.item_to_sell_amount.wrapping_mul(n);
    if !env.item_allowed(o.item_to_sell_id, m.restriction) || !env.item_allowed(o.currency_id, m.restriction) {
        return false;
    }
    if o.item_to_sell_id == SCRAP && o.received_quantity_multiplier != 1.0 {
        want = stock::get_total_received_merchandise_for_order(env, o.item_to_sell_amount, o.received_quantity_multiplier).wrapping_mul(n);
    }
    let held: i32 = items.iter().map(|&i| stock_list[i].amount).sum();
    if want > held {
        return false;
    }
    let lookup = if o.currency_is_bp { BLUEPRINT_BASE } else { o.currency_id };
    let currency: Vec<Stack> = env.buyer_items(buyer, lookup).into_iter().filter(|s| pays(m, &o, s)).collect();
    if currency.is_empty() {
        return false;
    }
    let have: i32 = currency.iter().map(|s| s.amount).sum();
    // the SellOrder overload: its (int, float) callee nests one deeper
    let unit = traced_on(env, "VendingMachine.GetTotalPriceForOrder", None, &[("currencyAmountPerItem", Value::Null), ("multiplier", Value::Null)], |_| {
        let mul = if o.price_multiplier != 0.0 { o.price_multiplier } else { 1.0 };
        stock::round_to_int(o.currency_amount_per_item as f32 * mul).max(1)
    });
    let price = unit.wrapping_mul(n);
    if have < price {
        return false;
    }
    m.transaction_active = true;
    let mut paid = 0;
    for s in &currency {
        let take = (price - paid).min(s.amount);
        env.take_currency(m, buyer, s.uid, take, s.amount <= take);
        paid += take;
        if paid >= price {
            break;
        }
    }
    let mut given = 0;
    for &i in &items {
        let s = &stock_list[i];
        let left = want - given;
        let whole = s.amount <= left;
        let amount = if whole { s.amount } else { left };
        given += amount;
        // vanilla returns with transactionActive still set
        if let Some(answer) = env.can_purchase(m, buyer, s.uid, amount, whole) {
            return answer;
        }
        if m.npc.is_some() {
            pricing::record_sale(env, m, index, amount, o.currency_amount_per_item);
        }
        env.give_sold(m, buyer, s.uid, amount, whole);
        if m.history.is_some() {
            let user = env.userid(buyer);
            register_customer(m, user);
        }
        if given >= want {
            break;
        }
    }
    if m.history.is_some() {
        let timestamp = env.epoch();
        add_purchase_history(m, PurchaseDetails {
            item_id: o.item_to_sell_id,
            amount: want,
            price_id: o.currency_id,
            price: paid,
            timestamp,
            item_is_bp: o.item_to_sell_is_bp,
            price_is_bp: o.currency_is_bp,
        });
    }
    stock::update_empty_flag(env, m);
    m.transaction_active = false;
    true
}

/// port: VendingMachine.RegisterCustomer
fn register_customer(m: &mut Machine, user: u64) {
    let Some((_, customers)) = m.history.as_mut() else { return };
    match customers.iter_mut().find(|c| c.0 == user) {
        Some(c) => c.1 += 1,
        None => customers.push((user, 1)),
    }
}

/// port: VendingMachine.AddPurchaseHistory — past `max_history` the oldest goes.
fn add_purchase_history(m: &mut Machine, d: PurchaseDetails) {
    let Some((history, _)) = m.history.as_mut() else { return };
    if history.len() > MAX_HISTORY {
        history.remove(0);
    }
    history.push(d);
}
