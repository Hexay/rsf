//! `NPCVendingMachine` / `InvisibleVendingMachine` small virtuals and init, and `NPCShopKeeper`'s
//! greeting and save (NPCVendingMachine.cs:100-160, 296-305, 416-560, 642; InvisibleVendingMachine.cs;
//! NPCShopKeeper.cs). Stock and pricing live in `rsf_deploy::vending`. Breadth pass: unwired.

// Negated float compares keep vanilla's NaN branches.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use rsf_physics::Vec3;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{NPCVendingMachine as ProtoNpcVending, ShopKeeper};

use crate::math::mathf::round_to_int;
use crate::math::rot::direction_2d;
use crate::math::unity::dot_v;

/// `EraRestriction.Vending` (the NPC machines' `CurrentEraRestriction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EraRestriction {
    Default,
    Vending,
}

/// port: NPCVendingMachine.get_CurrentEraRestriction
#[crate::probe::hit]
pub fn current_era_restriction() -> EraRestriction {
    EraRestriction::Vending
}

/// port: NPCVendingMachine.get_ShouldRecordStats
#[crate::probe::hit]
pub fn should_record_stats() -> bool {
    false
}

/// port: NPCVendingMachine.get_BlockOrderRefreshOnLoad
/// port: InvisibleVendingMachine.get_BlockOrderRefreshOnLoad
/// — false on a plain NPC machine; an invisible one's `canRefreshOrders`.
#[crate::probe::hit]
pub fn block_order_refresh_on_load(invisible: bool, can_refresh_orders: bool) -> bool {
    invisible && can_refresh_orders
}

/// port: NPCVendingMachine.get_CanApplyDynamicPricing — `enabled` = `DynamicPricingEnabled`.
#[crate::probe::hit]
pub fn can_apply_dynamic_pricing(bypass_dynamic_pricing: bool, enabled: bool) -> bool {
    !bypass_dynamic_pricing && enabled
}

/// The wipe-frequency tags `ScaledByWipeUpdateFrequency` caches (`ConVar.Server.tags`, case-insensitive).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WipeTags {
    pub cached: Option<(bool, bool)>,
    pub price_update_frequency_default: f32,
    pub price_update_frequency_bi_weekly: f32,
    pub price_update_frequency_weekly: f32,
}

impl WipeTags {
    pub fn new() -> Self {
        Self { cached: None, price_update_frequency_default: 3.0, price_update_frequency_bi_weekly: 2.0, price_update_frequency_weekly: 1.0 }
    }
}

/// port: NPCVendingMachine.get_ScaledByWipeUpdateFrequency — hours. TODO(exact): `string.Contains`
/// with `CompareOptions.IgnoreCase` is culture-aware; ASCII lowercase here.
#[crate::probe::hit]
pub fn scaled_by_wipe_update_frequency(t: &mut WipeTags, server_tags: &str) -> f32 {
    let (bi, weekly) = *t.cached.get_or_insert_with(|| {
        let l = server_tags.to_ascii_lowercase();
        (l.contains("biweekly"), l.contains("weekly"))
    });
    if bi {
        t.price_update_frequency_bi_weekly
    } else if weekly {
        t.price_update_frequency_weekly
    } else {
        t.price_update_frequency_default
    }
}

/// port: NPCVendingMachine.GetTranslationToken — `Phrase.token`.
#[crate::probe::hit]
pub fn get_translation_token(phrase_token: &str) -> &str {
    phrase_token
}

/// What `DynamicPricingServerInit` sets and schedules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicPricingInit {
    pub time_to_next_sales_update: f32,
    pub last_hour_check: f32,
    /// `BypassDynamicPricing = true` inside the deep sea.
    pub bypass: bool,
    /// `InvokeRandomized(HourCheck, 1, 15, 0.1)`.
    pub hour_check: (f32, f32, f32),
}

/// port: NPCVendingMachine.DynamicPricingServerInit — `interval_seconds` = `IntervalSeconds`.
#[crate::probe::hit]
pub fn dynamic_pricing_server_init(interval_seconds: f32, bypass: bool, inside_deep_sea: bool) -> DynamicPricingInit {
    DynamicPricingInit {
        time_to_next_sales_update: interval_seconds,
        last_hour_check: 0.0,
        bypass: bypass || inside_deep_sea,
        hour_check: (1.0, 15.0, 0.1),
    }
}

/// port: NPCVendingMachine.PostServerLoad — after the base's: `Invoke(InstallFromVendingOrders, 1)`
/// unless the machine blocks the refresh (the returned delay).
#[crate::probe::hit]
pub fn post_server_load(block_order_refresh_on_load: bool) -> Option<f32> {
    (!block_order_refresh_on_load).then_some(1.0)
}

/// port: NPCVendingMachine.InstallDefaultSellOrders — the base's only (a new, empty order list).
#[crate::probe::hit]
pub fn install_default_sell_orders() {}

/// `NPCVendingOrder.Entry.randomDetails`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RandomPrice {
    pub very_low_price_chance: f32,
    pub min_price: i32,
    pub max_price: i32,
    pub very_low_price_min: i32,
    pub very_low_price_max: i32,
}

/// port: NPCVendingOrder+EntryRandom.GetRandomPrice — rounded to a multiple of 5.
/// `value` = `Random.value`, `range_int` = `Random.Range(int,int)`.
#[crate::probe::hit]
pub fn get_random_price(r: &RandomPrice, value: f32, range_int: impl FnOnce(i32, i32) -> i32) -> i32 {
    let num = if !(value < r.very_low_price_chance) {
        range_int(r.min_price, r.max_price + 1)
    } else {
        range_int(r.very_low_price_min, r.very_low_price_max + 1)
    };
    round_to_int(((f64::from(num as f32) + 2.5) / 5.0) as f32) * 5
}

/// One `NPCVendingOrder.Entry` as `SmartAddItemForSale` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderEntry {
    pub sell_item: i32,
    pub sell_item_amount: i32,
    pub currency_item: i32,
    pub currency_amount: i32,
    pub random: Option<RandomPrice>,
    pub sell_item_as_bp: bool,
    pub currency_as_bp: bool,
    pub max_stock: i32,
}

/// `AddItemForSale(itemID, amount, currencyID, currencyPerTransaction, bpState, maxStock)`'s arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddForSale {
    pub item_id: i32,
    pub amount: i32,
    pub currency_id: i32,
    pub currency_per_transaction: i32,
    pub bp_state: u8,
    pub max_stock: i32,
}

/// port: NPCVendingMachine.SmartAddItemForSale — the random price draws only for `useRandom`
/// entries; `bp_state` = `GetBPState` (1 sell item, 2 currency, 3 both).
#[crate::probe::hit]
pub fn smart_add_item_for_sale(ent: &OrderEntry, value: impl FnOnce() -> f32, range_int: impl FnOnce(i32, i32) -> i32) -> AddForSale {
    let price = match &ent.random {
        Some(r) => get_random_price(r, value(), range_int),
        None => ent.currency_amount,
    };
    AddForSale {
        item_id: ent.sell_item,
        amount: ent.sell_item_amount,
        currency_id: ent.currency_item,
        currency_per_transaction: price,
        bp_state: u8::from(ent.sell_item_as_bp) | (u8::from(ent.currency_as_bp) << 1),
        max_stock: ent.max_stock,
    }
}

/// port: InvisibleVendingMachine.GetMachineAtPosition — the first machine (registry order) nearer
/// than `tolerance`; `machines` = (net id, `Distance(position)`).
#[crate::probe::hit]
pub fn get_machine_at_position(tolerance: f32, machines: &[(u64, f32)]) -> Option<u64> {
    machines.iter().find(|m| m.1 < tolerance).map(|m| m.0)
}

/// port: InvisibleVendingMachine.Save — the `npcVendingMachine` part (the `vmoIndex` is the manifest's).
#[crate::probe::hit]
pub fn invisible_save(cached_shop_keeper: u64, next_order_refresh: f32, cached_time: f32) -> ProtoNpcVending {
    ProtoNpcVending { attached_npc: NetworkableId(cached_shop_keeper), next_refresh: next_order_refresh - cached_time }
}

/// What `InvisibleVendingMachine.ServerInit` adds after `NPCVendingMachine.ServerInit`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvisibleInit {
    /// `nextOrderRefresh`'s target `Time.time` and `InvokeRepeating(CheckSellOrderRefresh, 30, 30)`.
    pub next_order_refresh: Option<f32>,
    /// "VENDING ORDERS NOT FOUND!" logged.
    pub missing_orders: bool,
}

/// port: InvisibleVendingMachine.ServerInit — `refresh_hours` = `Server.waterWellNpcSalesRefreshFrequency`;
/// the machine joins `allMachines` (the caller's registry).
#[crate::probe::hit]
pub fn invisible_server_init(can_refresh_orders: bool, refresh_hours: f32, now: f32, manifest_index: i32, rentable: bool) -> InvisibleInit {
    let missing_orders = manifest_index == -1 && !rentable;
    if missing_orders {
        tracing::error!("VENDING ORDERS NOT FOUND! Did you forget to add these orders to the VMOManifest?");
    }
    let next_order_refresh =
        can_refresh_orders.then(|| (f64::from(now) + f64::from((f64::from(refresh_hours) * 60.0 * 60.0) as f32)) as f32);
    InvisibleInit { next_order_refresh, missing_orders }
}

/// port: NPCShopKeeper.UpdateProtectionFromClothing — empty: clothing never protects a keeper.
#[crate::probe::hit]
pub fn update_protection_from_clothing() {}

/// port: NPCShopKeeper.Save
#[crate::probe::hit]
pub fn shop_keeper_save(vending_ref: u64) -> ShopKeeper {
    ShopKeeper { vending_ref: NetworkableId(vending_ref) }
}

/// port: NPCShopKeeper.Load — the stored ref (unchanged without a message).
#[crate::probe::hit]
pub fn shop_keeper_load(vending_ref: u64, msg: Option<&ShopKeeper>) -> u64 {
    msg.map_or(vending_ref, |m| m.vending_ref.0)
}

/// port: NPCShopKeeper.DelayedSleepEnd — `EndSleeping()` (the caller's).
#[crate::probe::hit]
pub fn delayed_sleep_end() {}

/// A subscriber of the keeper's network group as `Greeting` filters it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GreetCandidate {
    pub id: u64,
    /// `basePlayer.Distance(this)`.
    pub distance: f32,
    /// Not client, not NPC, not the keeper.
    pub eligible: bool,
    /// `IsVisible(keeper eyes)`.
    pub visible: bool,
    pub eyes: Vec3,
}

/// What `Greeting` did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GreetResult {
    /// `ClientNotifyShopEvent(4)` to the group, at this player.
    pub waved_at: Option<u64>,
    /// `SetAimDirection`.
    pub aim: Vec3,
    pub last_waved_at: Option<u64>,
}

/// port: NPCShopKeeper.Greeting — None: no eyes or no close connection within 10 m (nothing done).
/// `subscribers` in group order; `initial_facing_dir` = `initialFacingDir`.
#[crate::probe::hit]
pub fn greeting(
    eyes: Option<Vec3>,
    any_close: bool,
    subscribers: &[GreetCandidate],
    last_waved_at: Option<u64>,
    initial_facing_dir: Vec3,
) -> Option<GreetResult> {
    let eyes = eyes?;
    if !any_close {
        return None;
    }
    let near: Vec<&GreetCandidate> = subscribers.iter().filter(|c| c.distance <= 10.0).collect();
    let pick = near.iter().find(|c| {
        c.eligible && c.visible && Some(c.id) != last_waved_at && !(dot_v(direction_2d(c.eyes, eyes), initial_facing_dir) < 0.2)
    });
    let mut last = last_waved_at;
    if pick.is_none() && !near.iter().any(|c| Some(c.id) == last_waved_at) {
        last = None;
    }
    Some(match pick {
        Some(c) => GreetResult { waved_at: Some(c.id), aim: direction_2d(c.eyes, eyes), last_waved_at: Some(c.id) },
        None => GreetResult { waved_at: None, aim: initial_facing_dir, last_waved_at: last },
    })
}
