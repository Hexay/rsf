//! `NPCVendingMachine` dynamic pricing: per-order sales data, the scrap-price discount/surcharge
//! and the received-scrap multiplier, the interval end (`HourCheck`).

use serde_json::Value;

use super::{Machine, SCRAP, VendingEnv, marker, stock};
use crate::env::traced;

/// The dynamic-pricing server vars (`NPCVendingMachine.*`) and `IntervalSeconds`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PricingConfig {
    pub enabled: bool,
    pub min: f32,
    pub max: f32,
    pub starting: f32,
    pub increase: f32,
    pub decrease: f32,
    /// `PriceUpdateFrequency*` for the server tags, hours (clamped to 0.5..=72 in [`interval_seconds`]).
    pub frequency_hours: f32,
}

impl Default for PricingConfig {
    fn default() -> Self {
        Self { enabled: true, min: 0.5, max: 2.0, starting: 2.0, increase: 0.1, decrease: 0.05, frequency_hours: 3.0 }
    }
}

/// port: NPCVendingMachine.get_IntervalSeconds
pub fn interval_seconds(cfg: &PricingConfig) -> f32 {
    clamp(cfg.frequency_hours, 0.5, 72.0) * 60.0 * 60.0
}

/// `Mathf.Clamp(float)`: min first, so an inverted range yields `min` (no panic, as f32::clamp would).
pub(crate) fn clamp(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// `NPCVendingMachine.SalesData`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SalesData {
    pub total_sales: u64,
    pub total_intervals: u64,
    pub sold_this_interval: u64,
    pub current_multiplier: f32,
    pub is_for_received_currency: bool,
}

impl SalesData {
    /// port: NPCVendingMachine.SalesData.GetAverageSalesPerInterval
    pub fn average(&self) -> f64 {
        if self.total_sales == 0 || self.total_intervals == 0 {
            return 0.0;
        }
        self.total_sales as f64 / self.total_intervals as f64
    }

    /// port: NPCVendingMachine.SalesData.ProcessEndOfInterval — above the running average the price
    /// rises (a received-scrap order's multiplier falls), else it drops; the first interval drops.
    pub fn process_end_of_interval(&mut self, cfg: &PricingConfig) {
        let before = self.average();
        let first = self.total_intervals == 0;
        self.total_sales += self.sold_this_interval;
        self.total_intervals += 1;
        self.sold_this_interval = 0;
        let step = if !(self.average() <= before || first) { cfg.increase } else { -cfg.decrease };
        if self.is_for_received_currency {
            self.current_multiplier -= step;
        } else {
            self.current_multiplier += step;
        }
        self.current_multiplier = clamp(self.current_multiplier, cfg.min, cfg.max);
    }
}

fn can_apply(m: &Machine) -> bool {
    m.npc.as_ref().is_some_and(|n| !n.bypass_dynamic_pricing && n.cfg.enabled)
}

/// port: NPCVendingMachine.CheckSalesDataLength — one record per order (a scrap-selling order is
/// for received currency and starts at the minimum, others at the starting surcharge).
pub fn check_sales_data_length(env: &mut dyn VendingEnv, m: &mut Machine, reset: bool) {
    traced(env, "NPCVendingMachine.CheckSalesDataLength", m.id, &[("reset", Value::from(reset))], |_| {
        let count = m.orders.len();
        let ids: Vec<i32> = m.orders.iter().map(|o| o.item_to_sell_id).collect();
        let Some(n) = m.npc.as_mut() else { return };
        if reset {
            n.sales = None;
        }
        if n.sales.as_ref().is_none_or(|s| s.len() != count) {
            n.sales = Some(ids.iter().map(|&id| {
                let scrap = id == SCRAP;
                SalesData {
                    total_sales: 0,
                    total_intervals: 0,
                    sold_this_interval: 0,
                    current_multiplier: if scrap { n.cfg.min } else { n.cfg.starting },
                    is_for_received_currency: scrap,
                }
            }).collect());
        }
    })
}

/// Sales record `slot`'s multiplier when dynamic pricing applies and `pick(forOrder)` holds, else 1.
/// `slot` counts the refreshed orders only, so a filtered refresh pairs slot 0 with a later order.
fn slot_multiplier(env: &mut dyn VendingEnv, m: &mut Machine, slot: i32, order: usize, pick: impl Fn(&super::SellOrder) -> bool) -> f32 {
    if m.npc.is_none() || !can_apply(m) {
        return 1.0;
    }
    if m.npc.as_ref().is_some_and(|n| !n.preserve_sales_data) {
        check_sales_data_length(env, m, false);
    }
    let sales = m.npc.as_ref().and_then(|n| n.sales.as_ref());
    let Some(s) = sales.and_then(|s| usize::try_from(slot).ok().and_then(|i| s.get(i))) else { return 1.0 };
    match m.orders.get(order) {
        Some(o) if pick(o) => s.current_multiplier,
        _ => 1.0,
    }
}

/// port: NPCVendingMachine.GetDiscountForSlot — scrap-priced orders only (player machines: 1).
pub fn get_discount_for_slot(env: &mut dyn VendingEnv, m: &mut Machine, slot: i32, order: usize) -> f32 {
    if m.npc.is_none() {
        return 1.0;
    }
    traced(env, "NPCVendingMachine.GetDiscountForSlot", m.id, &[("sellOrderSlot", Value::from(slot))], |env| {
        slot_multiplier(env, m, slot, order, |o| o.currency_id == SCRAP)
    })
}

/// port: NPCVendingMachine.GetReceivedQuantityMultiplier — scrap-selling orders only.
pub fn get_received_quantity_multiplier(env: &mut dyn VendingEnv, m: &mut Machine, slot: i32, order: usize) -> f32 {
    if m.npc.is_none() {
        return 1.0;
    }
    traced(env, "NPCVendingMachine.GetReceivedQuantityMultiplier", m.id, &[("sellOrderSlot", Value::from(slot))], |env| {
        slot_multiplier(env, m, slot, order, |o| o.item_to_sell_id == SCRAP)
    })
}

/// port: NPCVendingMachine.RecordSale — a received-currency order counts the currency, others the
/// items received.
pub fn record_sale(env: &mut dyn VendingEnv, m: &mut Machine, index: i32, received: i32, currency: i32) {
    let args = [("index", Value::from(index)), ("countReceived", Value::from(received)), ("currencyUsed", Value::from(currency))];
    traced(env, "NPCVendingMachine.RecordSale", m.id, &args, |env| {
        if !can_apply(m) {
            return;
        }
        check_sales_data_length(env, m, false);
        let Some(s) = m.npc.as_mut().and_then(|n| n.sales.as_mut()).and_then(|s| s.get_mut(index as usize)) else { return };
        let n = if s.is_for_received_currency { currency } else { received };
        s.sold_this_interval = s.sold_this_interval.wrapping_add(n as u64);
    })
}

/// port: NPCVendingMachine.HourCheck — `elapsed` is `lastHourCheck` (seconds since the last check);
/// every interval that ended processes the sales data, the marker and the stock refresh.
pub fn hour_check(env: &mut dyn VendingEnv, m: &mut Machine, elapsed: f32) {
    traced(env, "NPCVendingMachine.HourCheck", m.id, &[], |env| {
        if !can_apply(m) {
            return;
        }
        let Some(n) = m.npc.as_mut() else { return };
        n.time_to_next_sales_update -= elapsed;
        while m.npc.as_ref().is_some_and(|n| n.time_to_next_sales_update < 0.0) {
            if let Some(n) = m.npc.as_mut() {
                n.time_to_next_sales_update += interval_seconds(&n.cfg);
                let cfg = n.cfg;
                for s in n.sales.iter_mut().flatten() {
                    s.process_end_of_interval(&cfg);
                }
            }
            marker::update_map_marker(env, m, false);
            stock::refresh_sell_order_stock_level(env, m, None);
            env.send_network_update(m.id);
        }
    })
}
