//! A vending machine node ↔ [`Machine`]: the recorded `sellOrders`, sales data, vending orders,
//! refill times and pending order; the same fields written back after the port.

use rsf_vectors::check::Observed;
use rsf_vectors::format::{f32_of, f32_val};
use rsf_vectors::{Node, Vector};
use serde_json::{Map, Value};

use super::bag::{Bags, Field};
use super::vending_env::VendOracle;
use crate::vending::{Entry, EntryRandom, Machine, Npc, Pending, PricingConfig, SalesData, SellOrder, VendingOrders, era};

const SO: &str = "sellOrders.sellOrders.*.";
const SD: &str = "allSalesData.*.";
const VO: &str = "vendingOrders.orders.*.";

struct Cols<'a>(&'a Node, &'a str);

impl Cols<'_> {
    fn col(&self, f: &str) -> Option<&Vec<Value>> {
        self.0.v.get(&format!("{}{f}", self.1)).and_then(Value::as_array)
    }
    fn len(&self, f: &str) -> usize {
        self.col(f).map_or(0, Vec::len)
    }
    fn get(&self, f: &str, i: usize) -> Result<&Value, String> {
        self.col(f).and_then(|a| a.get(i)).ok_or_else(|| format!("{}{f} not recorded", self.1))
    }
    fn i(&self, f: &str, i: usize) -> Result<i32, String> {
        self.get(f, i)?.as_i64().map(|x| x as i32).ok_or_else(|| format!("{f}: not an int"))
    }
    fn u(&self, f: &str, i: usize) -> Result<u64, String> {
        self.get(f, i)?.as_u64().ok_or_else(|| format!("{f}: not a u64"))
    }
    fn b(&self, f: &str, i: usize) -> Result<bool, String> {
        self.get(f, i)?.as_bool().ok_or_else(|| format!("{f}: not a bool"))
    }
    fn f(&self, f: &str, i: usize) -> Result<f32, String> {
        f32_of(self.get(f, i)?).ok_or_else(|| format!("{f}: not a float"))
    }
}

fn int(n: &Node, k: &str) -> Option<i64> {
    n.v.get(k).and_then(Value::as_i64)
}

fn float(v: Option<&Value>) -> Option<f32> {
    v.and_then(f32_of)
}

fn orders(n: &Node) -> Result<Vec<SellOrder>, String> {
    let c = Cols(n, SO);
    (0..c.len("itemToSellID")).map(|i| {
        let attachments = c.get("attachmentsList", i)?.as_array().map(|a| a.iter().filter_map(|x| x.as_i64()).map(|x| x as i32).collect());
        Ok(SellOrder {
            item_to_sell_id: c.i("itemToSellID", i)?,
            item_to_sell_amount: c.i("itemToSellAmount", i)?,
            currency_id: c.i("currencyID", i)?,
            currency_amount_per_item: c.i("currencyAmountPerItem", i)?,
            in_stock: c.i("inStock", i)?,
            currency_is_bp: c.b("currencyIsBP", i)?,
            item_to_sell_is_bp: c.b("itemToSellIsBP", i)?,
            item_condition: c.f("itemCondition", i)?,
            item_condition_max: c.f("itemConditionMax", i)?,
            instance_data: c.i("instanceData", i)?,
            attachments,
            total_attachment_slots: c.i("totalAttachmentSlots", i)?,
            ammo_type: c.i("ammoType", i)?,
            ammo_count: c.i("ammoCount", i)?,
            price_multiplier: c.f("priceMultiplier", i)?,
            received_quantity_multiplier: c.f("receivedQuantityMultiplier", i)?,
            sell_skin_id: c.u("sellSkinId", i)?,
            cost_skin_id: c.u("costSkinId", i)?,
        })
    }).collect()
}

fn npc(n: &Node, v: &Vector) -> Result<Npc, String> {
    let s = |k: &str| v.pre.s.get(&format!("NPCVendingMachine.{k}"));
    let cfg = PricingConfig {
        enabled: s("DynamicPricingEnabled").and_then(Value::as_bool).ok_or("pricing statics")?,
        min: float(s("MinimumPriceMultiplier")).ok_or("pricing statics")?,
        max: float(s("MaximumPriceMultiplier")).ok_or("pricing statics")?,
        starting: float(s("StartingPriceMultiplier")).ok_or("pricing statics")?,
        increase: float(s("PriceIncreaseAmount")).ok_or("pricing statics")?,
        decrease: float(s("PriceDecreaseAmount")).ok_or("pricing statics")?,
        ..Default::default()
    };
    let sd = Cols(n, SD);
    let sales = sd.col("TotalSales").map(|a| (0..a.len()).map(|i| Ok(SalesData {
        total_sales: sd.u("TotalSales", i)?,
        total_intervals: sd.u("TotalIntervals", i)?,
        sold_this_interval: sd.u("SoldThisInterval", i)?,
        current_multiplier: sd.f("CurrentMultiplier", i)?,
        is_for_received_currency: sd.b("IsForReceivedCurrency", i)?,
    })).collect::<Result<Vec<_>, String>>()).transpose()?;
    let vo = Cols(n, VO);
    let entries = vo.col("sellItem.itemid").map(|a| (0..a.len()).map(|i| Ok(Entry {
        sell_item: vo.i("sellItem.itemid", i)?,
        sell_item_amount: vo.i("sellItemAmount", i)?,
        sell_item_as_bp: vo.b("sellItemAsBP", i)?,
        currency_item: vo.i("currencyItem.itemid", i)?,
        currency_amount: vo.i("currencyAmount", i)?,
        currency_as_bp: vo.b("currencyAsBP", i)?,
        max_stock: vo.i("maxStock", i)?,
        refill_amount: vo.i("refillAmount", i)?,
        refill_delay: vo.f("refillDelay", i)?,
        random: EntryRandom {
            use_random: vo.b("randomDetails.useRandom", i)?,
            weight: vo.f("randomDetails.weight", i)?,
            min_price: vo.i("randomDetails.minPrice", i)?,
            max_price: vo.i("randomDetails.maxPrice", i)?,
            very_low_price_chance: vo.f("randomDetails.veryLowPriceChance", i)?,
            very_low_price_min: vo.i("randomDetails.veryLowPriceMin", i)?,
            very_low_price_max: vo.i("randomDetails.veryLowPriceMax", i)?,
        },
    })).collect::<Result<Vec<_>, String>>()).transpose()?;
    let refill_times = n.v.get("refillTimes").and_then(Value::as_array).map(|a| a.iter().map(|x| f32_of(x).unwrap_or(0.0)).collect());
    Ok(Npc {
        sales,
        time_to_next_sales_update: float(n.v.get("timeToNextSalesUpdate")).ok_or("timeToNextSalesUpdate")?,
        preserve_sales_data: n.v.get("preserveSalesData").and_then(Value::as_bool).unwrap_or(false),
        bypass_dynamic_pricing: n.v.get("BypassDynamicPricing").and_then(Value::as_bool).unwrap_or(false),
        refill_times,
        starting_stock: int(n, "StartingStock").ok_or("StartingStock")? as i32,
        orders: entries.map(|orders| VendingOrders { orders, ..Default::default() }),
        alternatives: Vec::new(),
        server_era: v.pre.s.get("ConVar.Server.Era").and_then(Value::as_i64).unwrap_or(0) as i32,
        cfg,
    })
}

/// An order's slots the item definition fixes (a container module's capacity, [`Def::icon_slots`]).
fn slots_known(itemid: i64, slots: i64) -> bool {
    slots == 0 || super::bag::def(itemid as i32).and_then(|d| d.icon_slots).is_some_and(|s| i64::from(s) == slots)
}

/// An order that picks up an item's contents, magazine or genetics during the call: the item's
/// insides are not recorded, so `post` is the only witness.
fn unrecorded_after(v: &Vector, n: &Node) -> bool {
    let Some(p) = n.id.and_then(|id| v.post.node(id)) else { return false };
    let ints = |m: &Node, k: &str| m.v.get(&format!("{SO}{k}")).and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_i64().unwrap_or(0)).collect::<Vec<_>>());
    let sold = ints(p, "itemToSellID").or_else(|| ints(n, "itemToSellID")).unwrap_or_default();
    let slots = ints(p, "totalAttachmentSlots").unwrap_or_default();
    slots.iter().enumerate().any(|(i, &s)| !slots_known(sold.get(i).copied().unwrap_or(0), s))
        || ["ammoType", "ammoCount", "instanceData"].iter().any(|k| ints(p, k).is_some_and(|a| a.iter().any(|&x| x != 0)))
}

pub fn machine_of(n: &Node, v: &Vector, bags: &mut Bags) -> Result<Machine, String> {
    let is_npc = match n.ty.as_str() {
        "VendingMachine" => false,
        "NPCVendingMachine" | "InvisibleVendingMachine" => true,
        t => return Err(format!("class not ported: {t}")),
    };
    let orders = orders(n)?;
    let unknown = |o: &SellOrder| {
        !slots_known(o.item_to_sell_id.into(), o.total_attachment_slots.into())
            || o.attachments.as_ref().is_some_and(|a| !a.is_empty())
            || o.ammo_type != 0
            || o.instance_data != 0
    };
    if orders.iter().any(unknown) || unrecorded_after(v, n) {
        return Err("item contents / magazine / genetics not recorded".into());
    }
    let cap = int(n, "inventory.capacity").ok_or("inventory.capacity")? as i32;
    bags.read(n, "inventory", cap)?;
    Ok(Machine {
        id: n.id.ok_or("node id")?,
        flags: int(n, "flags").unwrap_or(0) as i32,
        orders,
        restriction: if is_npc { era::VENDING } else { era::PLAYER },
        shop_name: n.v.get("shopName").and_then(Value::as_str).unwrap_or_default().to_owned(),
        pending: Pending {
            player: None,
            sell_order_id: int(n, "vend_sellOrderID").unwrap_or(-1) as i32,
            transactions: int(n, "vend_numberOfTransactions").unwrap_or(-1) as i32,
        },
        pending_item_id: int(n, "__sync_PendingItemId").unwrap_or(0) as i32,
        transaction_active: n.v.get("transactionActive").and_then(Value::as_bool).unwrap_or(false),
        history: (!is_npc).then(Default::default),
        marker: n.v.get("myMarker").and_then(Value::as_u64).filter(|&x| x != 0),
        has_marker_prefab: true,
        invisible: n.ty == "InvisibleVendingMachine",
        max_currency_volume: 1,
        npc: if is_npc { Some(npc(n, v)?) } else { None },
        ..Default::default()
    })
}

fn put(n: &Node, out: &mut Map<String, Value>, k: &str, val: Value) {
    if n.v.get(k).is_some_and(|x| !x.is_null()) || k.starts_with(SD) || k == "refillTimes" {
        out.insert(k.into(), val);
    }
}

fn col<T>(xs: &[T], f: impl Fn(&T) -> Value) -> Value {
    Value::Array(xs.iter().map(f).collect())
}

pub fn write_machine(env: &mut VendOracle, v: &Vector, m: &Machine, ret: Option<Value>, hour: bool) -> Observed {
    let mut o = Observed { ret, calls: std::mem::take(&mut env.o.trace.calls), ..Default::default() };
    for n in &v.pre.nodes {
        let Some(id) = n.id else { continue };
        let mut f = Map::new();
        if id == m.id {
            write_fields(n, m, hour.then(|| v.pre.time()).flatten(), &mut f);
            env.bags.write(n, "inventory", &mut f);
        }
        env.bags.write(n, "inventory.containerMain", &mut f);
        env.bags.write(n, "inventory.containerBelt", &mut f);
        // a killed marker is recorded under a null id (its net id is gone): nothing to write at its old id
        if let Some((mk, true)) = env.markers.get(&id) {
            put(n, &mut f, "flags", Value::from(mk.flags));
            put(n, &mut f, "markerShopName", Value::from(mk.shop_name.clone()));
            put(n, &mut f, "server_vendingMachine", Value::from(mk.vm));
        }
        if !f.is_empty() {
            o.nodes.insert(id, f);
        }
        if let Some(s) = env.inv.get(&id).filter(|_| n.inv.is_some()) {
            o.inv.insert(id, s.iter().cloned().collect());
        }
    }
    if v.pre.rng.is_some() {
        o.rng = Some(env.rng.s.map(i64::from));
    }
    o
}

fn write_fields(n: &Node, m: &Machine, now: Option<f32>, f: &mut Map<String, Value>) {
    put(n, f, "flags", Value::from(m.flags));
    let os = &m.orders;
    let cols: [(&str, Value); 18] = [
        ("itemToSellID", col(os, |o| Value::from(o.item_to_sell_id))),
        ("itemToSellAmount", col(os, |o| Value::from(o.item_to_sell_amount))),
        ("currencyID", col(os, |o| Value::from(o.currency_id))),
        ("currencyAmountPerItem", col(os, |o| Value::from(o.currency_amount_per_item))),
        ("inStock", col(os, |o| Value::from(o.in_stock))),
        ("currencyIsBP", col(os, |o| Value::from(o.currency_is_bp))),
        ("itemToSellIsBP", col(os, |o| Value::from(o.item_to_sell_is_bp))),
        ("itemCondition", col(os, |o| f32_val(o.item_condition))),
        ("itemConditionMax", col(os, |o| f32_val(o.item_condition_max))),
        ("instanceData", col(os, |o| Value::from(o.instance_data))),
        ("attachmentsList", col(os, |o| Value::from(o.attachments.clone()))),
        ("totalAttachmentSlots", col(os, |o| Value::from(o.total_attachment_slots))),
        ("ammoType", col(os, |o| Value::from(o.ammo_type))),
        ("ammoCount", col(os, |o| Value::from(o.ammo_count))),
        ("priceMultiplier", col(os, |o| f32_val(o.price_multiplier))),
        ("receivedQuantityMultiplier", col(os, |o| f32_val(o.received_quantity_multiplier))),
        ("sellSkinId", col(os, |o| Value::from(o.sell_skin_id))),
        ("costSkinId", col(os, |o| Value::from(o.cost_skin_id))),
    ];
    for (k, val) in cols {
        put(n, f, &format!("{SO}{k}"), val);
    }
    put(n, f, "vend_sellOrderID", Value::from(m.pending.sell_order_id));
    put(n, f, "vend_numberOfTransactions", Value::from(m.pending.transactions));
    put(n, f, "__sync_PendingItemId", Value::from(m.pending_item_id));
    put(n, f, "transactionActive", Value::from(m.transaction_active));
    f.insert("myMarker".into(), Value::from(m.marker));
    let Some(npc) = &m.npc else { return };
    let sales = npc.sales.as_deref();
    let sd: [Field<SalesData>; 5] = [
        ("TotalSales", |s| Value::from(s.total_sales)),
        ("TotalIntervals", |s| Value::from(s.total_intervals)),
        ("SoldThisInterval", |s| Value::from(s.sold_this_interval)),
        ("CurrentMultiplier", |s| f32_val(s.current_multiplier)),
        ("IsForReceivedCurrency", |s| Value::from(s.is_for_received_currency)),
    ];
    for (k, get) in sd {
        put(n, f, &format!("{SD}{k}"), sales.map_or(Value::Null, |s| col(s, get)));
    }
    put(n, f, "timeToNextSalesUpdate", f32_val(npc.time_to_next_sales_update));
    put(n, f, "preserveSalesData", Value::from(npc.preserve_sales_data));
    put(n, f, "refillTimes", npc.refill_times.as_deref().map_or(Value::Null, |t| col(t, |x| f32_val(*x))));
    if let Some(t) = now {
        f.insert("lastHourCheck.time".into(), f32_val(t));
    }
}
