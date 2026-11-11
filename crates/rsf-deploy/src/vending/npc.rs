//! `NPCVendingMachine`: its `NPCVendingOrder` asset (out/truth/<build>/vending.json), installing
//! the orders (random picks and prices when the asset says so), stock caps and `Refill`.

use serde_json::Value;

use super::{BLUEPRINT_BASE, Machine, PricingConfig, SalesData, VendingEnv, stock};
use crate::env::traced;

/// `NPCVendingOrder.EntryRandom`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EntryRandom {
    pub use_random: bool,
    pub weight: f32,
    pub min_price: i32,
    pub max_price: i32,
    pub very_low_price_chance: f32,
    pub very_low_price_min: i32,
    pub very_low_price_max: i32,
}

/// `NPCVendingOrder.Entry`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry {
    pub sell_item: i32,
    pub sell_item_amount: i32,
    pub sell_item_as_bp: bool,
    pub currency_item: i32,
    pub currency_amount: i32,
    pub currency_as_bp: bool,
    pub max_stock: i32,
    pub refill_amount: i32,
    pub refill_delay: f32,
    pub random: EntryRandom,
}

/// An `NPCVendingOrder` asset.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VendingOrders {
    pub name: String,
    /// `AllowedEras` (`Era` values).
    pub allowed_eras: Vec<i32>,
    pub orders: Vec<Entry>,
}

/// An NPC machine's state besides [`Machine`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Npc {
    pub sales: Option<Vec<SalesData>>,
    pub time_to_next_sales_update: f32,
    pub preserve_sales_data: bool,
    pub bypass_dynamic_pricing: bool,
    pub refill_times: Option<Vec<f32>>,
    pub starting_stock: i32,
    /// `vendingOrders`
    pub orders: Option<VendingOrders>,
    /// `alternativeVendingOrders`
    pub alternatives: Vec<VendingOrders>,
    /// `ConVar.Server.Era`
    pub server_era: i32,
    pub cfg: PricingConfig,
}

/// port: NPCVendingMachine.GetMaxStock — a negative entry cap means the machine's `StartingStock`.
pub fn get_max_stock(env: &mut dyn VendingEnv, m: &Machine, order_max: i32) -> i32 {
    traced(env, "NPCVendingMachine.GetMaxStock", m.id, &[("orderMaxStock", Value::from(order_max))], |_| {
        if order_max < 0 { m.npc.as_ref().map_or(0, |n| n.starting_stock) } else { order_max }
    })
}

/// port: NPCVendingMachine.GetBPState — 1 sell item, 2 currency, 3 both.
pub fn get_bp_state(env: &mut dyn VendingEnv, m: &Machine, sell_bp: bool, currency_bp: bool) -> u8 {
    let args = [("sellItemAsBP", Value::from(sell_bp)), ("currencyItemAsBP", Value::from(currency_bp))];
    traced(env, "NPCVendingMachine.GetBPState", m.id, &args, |_| match (sell_bp, currency_bp) {
        (true, true) => 3,
        (false, true) => 2,
        (true, false) => 1,
        _ => 0,
    })
}

/// port: NPCVendingOrder.EntryRandom.GetRandomPrice — `value`, then a range draw; rounded to 5.
pub fn get_random_price(env: &mut dyn VendingEnv, r: &EntryRandom) -> i32 {
    let n = if env.random_value() < r.very_low_price_chance {
        env.random_range_int(r.very_low_price_min, r.very_low_price_max + 1)
    } else {
        env.random_range_int(r.min_price, r.max_price + 1)
    };
    stock::round_to_int((n as f32 + 2.5) / 5.0) * 5
}

/// port: NPCVendingOrder.GetRandomEntries — `count` weighted picks without replacement.
pub fn get_random_entries(env: &mut dyn VendingEnv, orders: &[Entry], count: i32) -> Vec<Entry> {
    let mut out = Vec::new();
    if orders.is_empty() || count <= 0 {
        return out;
    }
    let mut taken = vec![false; orders.len()];
    let mut total: f32 = orders.iter().map(|e| e.random.weight).sum();
    for _ in 0..count.min(orders.len() as i32) {
        if total == 0.0 {
            break;
        }
        let mut r = env.random_range(0.0, total);
        for (i, e) in orders.iter().enumerate() {
            if taken[i] {
                continue;
            }
            if r < e.random.weight {
                out.push(*e);
                taken[i] = true;
                total -= e.random.weight;
                break;
            }
            r -= e.random.weight;
        }
    }
    out
}

/// port: NPCVendingMachine.AddItemForSale — the order, then `GetMaxStock` orders' worth of stock
/// (blueprints one by one, items as one `AddItem`), then a full stock refresh.
#[allow(clippy::too_many_arguments)]
pub fn add_item_for_sale(env: &mut dyn VendingEnv, m: &mut Machine, item: i32, amount: i32, currency: i32, price: i32, bp: u8, max_stock: i32) {
    let args = [
        ("itemID", Value::from(item)),
        ("amountToSell", Value::from(amount)),
        ("currencyID", Value::from(currency)),
        ("currencyPerTransaction", Value::from(price)),
        ("bpState", Value::from(bp)),
        ("maxStock", Value::from(max_stock)),
    ];
    traced(env, "NPCVendingMachine.AddItemForSale", m.id, &args, |env| {
        stock::add_sell_order(env, m, item, amount, currency, price, bp, 0, 0);
        m.transaction_active = true;
        let n = get_max_stock(env, m, max_stock);
        if bp == 1 || bp == 3 {
            for _ in 0..n {
                env.insert_new(m.id, BLUEPRINT_BASE, item);
            }
        } else {
            env.add_item(m.id, item, amount.wrapping_mul(n));
        }
        m.transaction_active = false;
        stock::refresh_sell_order_stock_level(env, m, None);
    })
}

/// `SmartAddItemForSale`: a random price when the entry asks for one.
fn smart_add_item_for_sale(env: &mut dyn VendingEnv, m: &mut Machine, e: &Entry) {
    let price = if e.random.use_random { get_random_price(env, &e.random) } else { e.currency_amount };
    let bp = get_bp_state(env, m, e.sell_item_as_bp, e.currency_as_bp);
    add_item_for_sale(env, m, e.sell_item, e.sell_item_amount, e.currency_item, price, bp, e.max_stock);
}

/// port: NPCVendingMachine.InstallFromVendingOrders — the era's alternative (an entry without eras
/// wins outright; otherwise the last one listing the server's era), then the orders replace the
/// machine's: up to 7 in asset order (keeping the sales data when the count is unchanged), else 7
/// random picks. `numSlots` 0 machines get capacity 128 (the engine's, at spawn).
pub fn install_from_vending_orders(env: &mut dyn VendingEnv, m: &mut Machine) {
    traced(env, "NPCVendingMachine.InstallFromVendingOrders", m.id, &[], |env| {
        let Some(n) = m.npc.as_mut() else { return };
        for alt in &n.alternatives {
            if alt.allowed_eras.is_empty() {
                n.orders = Some(alt.clone());
                break;
            }
            if alt.allowed_eras.contains(&n.server_era) {
                n.orders = Some(alt.clone());
            }
        }
        let Some(orders) = n.orders.clone() else { return };
        let count = m.orders.len();
        m.orders.clear();
        env.clear_inventory(m.id);
        if orders.orders.len() <= 7 {
            if let Some(n) = m.npc.as_mut() {
                n.preserve_sales_data = count == orders.orders.len();
            }
            for e in &orders.orders {
                smart_add_item_for_sale(env, m, e);
            }
            if let Some(n) = m.npc.as_mut() {
                n.preserve_sales_data = false;
            }
            return;
        }
        for e in get_random_entries(env, &orders.orders, 7) {
            smart_add_item_for_sale(env, m, &e);
        }
    })
}

/// port: NPCVendingMachine.Refill — each entry past its refill time tops up by at most
/// `refillAmount` orders toward `GetMaxStock`, then waits `refillDelay` (realtime).
pub fn refill(env: &mut dyn VendingEnv, m: &mut Machine) {
    traced(env, "NPCVendingMachine.Refill", m.id, &[], |env| {
        let Some(orders) = m.npc.as_ref().and_then(|n| n.orders.clone()) else { return };
        if let Some(n) = m.npc.as_mut()
            && n.refill_times.is_none()
        {
            n.refill_times = Some(vec![0.0; orders.orders.len()]);
        }
        for (i, e) in orders.orders.iter().enumerate() {
            let due = m.npc.as_ref().and_then(|n| n.refill_times.as_ref()?.get(i).copied()).unwrap_or(0.0);
            if env.realtime() <= due {
                continue;
            }
            let stock = env.stock(m.id);
            let have: i32 = if e.sell_item_as_bp {
                stock.iter().filter(|s| s.itemid == BLUEPRINT_BASE && s.blueprint_target == e.sell_item).map(|s| s.amount).sum()
            } else {
                stock.iter().filter(|s| s.itemid == e.sell_item).map(|s| s.amount).sum()
            };
            let orders_held = have / e.sell_item_amount;
            let add = (get_max_stock(env, m, e.max_stock) - orders_held).min(e.refill_amount) * e.sell_item_amount;
            if add > 0 {
                m.transaction_active = true;
                if e.sell_item_as_bp {
                    env.create_into(m.id, BLUEPRINT_BASE, add, e.sell_item);
                } else {
                    env.create_into(m.id, e.sell_item, add, 0);
                }
                m.transaction_active = false;
            }
            let at = env.realtime() + e.refill_delay;
            if let Some(t) = m.npc.as_mut().and_then(|n| n.refill_times.as_mut()).and_then(|t| t.get_mut(i)) {
                *t = at;
            }
        }
    })
}
