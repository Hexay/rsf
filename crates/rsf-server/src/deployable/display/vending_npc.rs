//! NPC vending machines' orders (`<rsf.truth>/vending.json`, truth `vending`) and
//! `InstallFromVendingOrders`, which PostServerLoad invokes 1 s after load (the lockstep start
//! list's `NPCVendingMachine.InstallFromVendingOrders`): the restored stock is replaced with new
//! items, which take net ids in vanilla's order.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{ItemInstanceData, VendingMachineSellOrder};
use serde_json::Value;

use super::vending::Vending;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::Item;
use crate::loot::LootInventory;
use crate::rand;
use crate::truth::ItemDefinitions;

/// `NPCVendingMachine.MaxVendingEntries`.
const MAX_ENTRIES: usize = 7;

#[derive(Debug, Clone)]
struct Entry {
    sell: String,
    sell_amount: i32,
    sell_bp: bool,
    currency: String,
    currency_amount: i32,
    currency_bp: bool,
    max_stock: i32,
    weight: f32,
    /// `EntryRandom` when `useRandom`: (minPrice, maxPrice, veryLowPriceChance, veryLowPriceMin, veryLowPriceMax).
    random: Option<(i32, i32, f32, i32, i32)>,
}

#[derive(Debug, Clone)]
struct Order {
    eras: Vec<String>,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone, Default)]
struct Machine {
    starting_stock: i32,
    default: Option<String>,
    alternatives: Vec<String>,
    /// InvisibleVendingMachine's `canRefreshOrders` (= BlockOrderRefreshOnLoad).
    block_on_load: bool,
    /// InvisibleVendingMachine's `vmoManifest`: a save's `vmoIndex` names its orders.
    manifest: Vec<Option<String>>,
}

#[derive(Resource, Debug, Default)]
pub struct VendingOrders {
    era: String,
    machines: HashMap<u32, Machine>,
    orders: HashMap<String, Order>,
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_owned)
}

fn int(v: &Value, k: &str) -> i32 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32
}

fn entry(v: &Value) -> Entry {
    let r = v.get("random").unwrap_or(&Value::Null);
    let fl = |o: &Value, k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let use_random = r.get("useRandom").and_then(Value::as_bool).unwrap_or(false);
    Entry {
        sell: s(v, "sellItem").unwrap_or_default(),
        sell_amount: int(v, "sellItemAmount"),
        sell_bp: v.get("sellItemAsBP").and_then(Value::as_bool).unwrap_or(false),
        currency: s(v, "currencyItem").unwrap_or_default(),
        currency_amount: int(v, "currencyAmount"),
        currency_bp: v.get("currencyAsBP").and_then(Value::as_bool).unwrap_or(false),
        max_stock: int(v, "maxStock"),
        weight: fl(r, "weight"),
        random: use_random.then(|| (int(r, "minPrice"), int(r, "maxPrice"), fl(r, "veryLowPriceChance"), int(r, "veryLowPriceMin"), int(r, "veryLowPriceMax"))),
    }
}

/// Reads vending.json; without it NPC machines keep their restored orders.
pub fn load(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("vending.json");
    let json: Value = match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => return tracing::warn!("vending orders: {}: {e} — none", path.display()),
    };
    let list = |v: &Value, k: &str| v.get(k).and_then(Value::as_array).into_iter().flatten().map(|x| x.as_str().map(str::to_owned)).collect::<Vec<_>>();
    let mut machines = HashMap::new();
    for v in json.get("prefabs").and_then(Value::as_object).into_iter().flatten().map(|p| p.1) {
        let m = Machine {
            starting_stock: int(v, "startingStock"),
            default: s(v, "vendingOrders"),
            alternatives: list(v, "alternatives").into_iter().flatten().collect(),
            block_on_load: v.get("canRefreshOrders").and_then(Value::as_bool).unwrap_or(false),
            manifest: list(v, "vmoManifest"),
        };
        machines.insert(v.get("prefabID").and_then(Value::as_u64).unwrap_or(0) as u32, m);
    }
    let orders = json.get("orders").and_then(Value::as_object).into_iter().flatten();
    let orders = orders
        .map(|(name, v)| {
            let eras = list(v, "eras").into_iter().flatten().collect();
            (name.clone(), Order { eras, entries: v.get("entries").and_then(Value::as_array).into_iter().flatten().map(entry).collect() })
        })
        .collect();
    tracing::info!("vending orders: {} NPC machine prefabs", machines.len());
    world.insert_resource(VendingOrders { era: s(&json, "era").unwrap_or_default(), machines, orders });
}

/// The machine's `vendingOrders`: a restored invisible machine's `vmoIndex`, else the prefab's;
/// an `alternativeVendingOrders` entry for the server's era replaces it.
fn orders_of(world: &World, e: Entity, m: &Machine) -> Option<Order> {
    let all = world.resource::<VendingOrders>();
    let saved = world.get::<Restored>(e).and_then(|r| r.0.vending_machine.as_ref()).map(|v| v.vmo_index);
    let mut name = match saved {
        Some(i) if !m.manifest.is_empty() => usize::try_from(i).ok().and_then(|i| m.manifest.get(i).cloned().flatten()),
        _ => m.default.clone(),
    };
    for alt in m.alternatives.iter().filter_map(|n| all.orders.get(n).map(|o| (n, o))) {
        if alt.1.eras.is_empty() || alt.1.eras.contains(&all.era) {
            name = Some(alt.0.clone());
            break;
        }
    }
    all.orders.get(&name?).cloned()
}

#[crate::probe::hit]
/// port: NPCVendingMachine.InstallFromVendingOrders — the sell orders and stock are replaced:
/// up to 7 orders each, else 7 weighted picks (`GetRandomEntries`). TODO: dynamic pricing's sales
/// data, the stock orders' condition/attachment fields.
pub fn install_from_vending_orders(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(m) = world.get_resource::<VendingOrders>().and_then(|v| v.machines.get(&prefab).cloned()) else { return };
    // PostServerLoad never invokes it on such a machine; ours' start list has it for every one
    if m.block_on_load && world.get::<Restored>(e).is_some() {
        return;
    }
    let Some(order) = orders_of(world, e, &m) else { return };
    if let Some(mut v) = world.get_mut::<Vending>(e) {
        v.orders.clear();
    }
    clear(world, e);
    let entries = if order.entries.len() <= MAX_ENTRIES { order.entries } else { random_entries(world, &order.entries) };
    for ent in &entries {
        add_item_for_sale(world, e, ent, m.starting_stock);
    }
    crate::deployable::ctx::update(world, e);
}

/// ItemContainer.Clear + ItemManager.DoRemoves: every item goes, its held entity killed.
fn clear(world: &mut World, e: Entity) {
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    inv.0.dirty = true;
    let held: Vec<u64> = inv.0.items.drain(..).map(|i| i.held_entity).filter(|&h| h != 0).collect();
    for h in held {
        if let Some(&he) = world.resource::<NetIndex>().0.get(&NetId(h)) {
            crate::entity::kill::kill(world, he);
        }
    }
}

#[crate::probe::hit]
/// port: NPCVendingOrder.GetRandomEntries
fn random_entries(world: &mut World, entries: &[Entry]) -> Vec<Entry> {
    let mut taken = vec![false; entries.len()];
    let mut sum: f32 = entries.iter().map(|x| x.weight).sum();
    let mut out = Vec::new();
    for _ in 0..MAX_ENTRIES.min(entries.len()) {
        if sum == 0.0 {
            break;
        }
        let mut r = rand::unpinned_range(world, "NPCVendingOrder.GetRandomEntries", 0.0, sum);
        for (l, x) in entries.iter().enumerate() {
            if taken[l] {
                continue;
            }
            if r < x.weight {
                out.push(x.clone());
                taken[l] = true;
                sum -= x.weight;
                break;
            }
            r -= x.weight;
        }
    }
    out
}

#[crate::probe::hit]
/// port: NPCVendingMachine.SmartAddItemForSale → AddItemForSale (AddSellOrder, then the stock: a
/// blueprint per unit, else `inventory.AddItem(amount × maxStock)`). TODO: RefreshSellOrderStockLevel's
/// condition, attachment and ammo fields.
fn add_item_for_sale(world: &mut World, e: Entity, ent: &Entry, starting_stock: i32) {
    let price = match ent.random {
        // EntryRandom.GetRandomPrice
        Some((min, max, low, low_min, low_max)) => {
            let n = if rand::unpinned_value(world, "EntryRandom.GetRandomPrice") < low {
                rand::range_int(world, "EntryRandom.GetRandomPrice", low_min, low_max + 1)
            } else {
                rand::range_int(world, "EntryRandom.GetRandomPrice", min, max + 1)
            };
            // Mathf.RoundToInt: ties to even
            ((n as f32 + 2.5) / 5.0).round_ties_even() as i32 * 5
        }
        None => ent.currency_amount,
    };
    let defs = world.resource::<ItemDefinitions>();
    let (Some(sell), Some(cost)) = (defs.by_name(&ent.sell).cloned(), defs.by_name(&ent.currency).map(|d| d.itemid)) else { return };
    let bp_base = defs.by_name("blueprintbase").map(|d| d.itemid);
    let order = VendingMachineSellOrder {
        item_to_sell_id: sell.itemid,
        item_to_sell_amount: ent.sell_amount.clamp(1, sell.stackable.max(1)),
        currency_id: cost,
        currency_amount_per_item: price.clamp(1, 10000),
        currency_is_bp: ent.currency_bp,
        item_to_sell_is_bp: ent.sell_bp,
        ..Default::default()
    };
    let stock = if ent.max_stock < 0 { starting_stock } else { ent.max_stock };
    if ent.sell_bp {
        for _ in 0..stock {
            let Some(mut item) = bp_base.and_then(|b| crate::item_create::create(world, b, 1)) else { break };
            item.instance_data = Some(Box::new(ItemInstanceData { blueprint_target: sell.itemid, ..Default::default() }));
            insert_or_remove(world, e, item);
        }
    } else {
        add_item(world, e, sell.itemid, ent.sell_amount * stock);
    }
    let in_stock = in_stock(world, e, &order);
    if let Some(mut v) = world.get_mut::<Vending>(e) {
        v.orders.push(VendingMachineSellOrder { in_stock, ..order });
    }
}

/// ItemContainer.AddItem (LimitStack.Existing): tops up a same-definition stack, then one new item.
fn add_item(world: &mut World, e: Entity, itemid: i32, mut amount: i32) {
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        for k in 0..inv.0.items.len() {
            if amount == 0 {
                return;
            }
            let max = inv.0.max_stackable(&inv.0.items[k]);
            let it = &mut inv.0.items[k];
            if it.itemid != itemid || max <= it.amount {
                continue;
            }
            it.amount += amount;
            amount = (it.amount - max).max(0);
            it.amount -= amount;
            inv.0.dirty = true;
        }
    }
    if amount > 0 && let Some(item) = crate::item_create::create(world, itemid, amount) {
        insert_or_remove(world, e, item);
    }
}

fn insert_or_remove(world: &mut World, e: Entity, item: Item) {
    let held = item.held_entity;
    let ok = world.get_mut::<LootInventory>(e).is_some_and(|mut inv| inv.0.insert(item).is_ok());
    if !ok && held != 0 && let Some(&he) = world.resource::<NetIndex>().0.get(&NetId(held)) {
        crate::entity::kill::kill(world, he);
    }
}

/// RefreshSellOrderStockLevel's `inStock`: the sellable amount over the order's amount.
fn in_stock(world: &World, e: Entity, o: &VendingMachineSellOrder) -> i32 {
    let Some(inv) = world.get::<LootInventory>(e) else { return 0 };
    let matches = |i: &&Item| match o.item_to_sell_is_bp {
        true => i.instance_data.as_ref().is_some_and(|d| d.blueprint_target == o.item_to_sell_id),
        false => i.itemid == o.item_to_sell_id,
    };
    inv.0.items.iter().filter(matches).map(|i| i.amount).sum::<i32>() / o.item_to_sell_amount.max(1)
}
