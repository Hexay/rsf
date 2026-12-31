//! Truth `vending.json` (tools/truth VendingDump.cs): every `NPCVendingMachine` prefab's
//! `vendingOrders` / `alternativeVendingOrders` assets, `RefillTime`, `StartingStock` and
//! `BypassDynamicPricing`, shop name, translation token, InvisibleVendingMachine's manifest
//! and `canRefreshOrders`; the `NPCVendingOrder` assets expanded.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_deploy::vending::{Entry, EntryRandom, VendingOrders};
use serde_json::Value;

use crate::truth::ItemDefinitions;

/// One NPC machine prefab's fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NpcDef {
    pub orders: Option<VendingOrders>,
    pub alternatives: Vec<VendingOrders>,
    pub refill_time: f32,
    pub starting_stock: i32,
    pub bypass_dynamic_pricing: bool,
    pub shop_name: String,
    /// `Phrase.token` (`GetTranslationToken`).
    pub translation_token: String,
    /// InvisibleVendingMachine `canRefreshOrders` (`BlockOrderRefreshOnLoad`).
    pub block_refresh_on_load: bool,
    /// InvisibleVendingMachine `vmoManifest`, by `vmoIndex`; `None` for an order list truth lacks.
    pub manifest: Vec<Option<VendingOrders>>,
}

#[derive(Resource, Debug, Default)]
pub struct VendingDefs {
    pub by_prefab: HashMap<u32, NpcDef>,
    /// Every `NPCVendingOrder` asset by name (a map entity's scene `vendingOrders`).
    named: HashMap<String, VendingOrders>,
    /// `MarketTerminal._deliveryEligible` with the real time it was computed at (`market::purchase`).
    pub delivery_eligible: Option<(f32, Vec<u64>)>,
}

/// `e`'s prefab's fields (defaults for a prefab truth lacks), with a map entity's scene-authored
/// `vendingOrders` and `Phrase.token` (`SceneFields`) in place of the prefab's.
pub fn of(world: &World, e: Entity) -> NpcDef {
    let prefab = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.prefab_id);
    let Some(d) = world.get_resource::<VendingDefs>() else { return NpcDef::default() };
    let mut def = d.by_prefab.get(&prefab).cloned().unwrap_or_default();
    let Some(scene) = world.get::<crate::entity::map_spawn::SceneFields>(e) else { return def };
    if let Some(o) = scene.vending_orders.as_deref().and_then(|n| d.named.get(n)) {
        def.orders = Some(o.clone());
    }
    if let Some(token) = &scene.translation_token {
        def.translation_token.clone_from(token);
    }
    def
}

/// The `vendingOrders` and shop name a root's prefab sets on the machine nested in it, as the dump's machine saved them.
pub fn nested_scene(world: &World, d: &crate::children::templates::ChildDef) -> Option<crate::entity::map_spawn::SceneFields> {
    let saved = d.disk.vending_machine.as_ref()?;
    let def = world.get_resource::<VendingDefs>()?.by_prefab.get(&d.prefab)?;
    let orders = usize::try_from(saved.vmo_index).ok().and_then(|i| def.manifest.get(i)?.as_ref());
    Some(crate::entity::map_spawn::SceneFields {
        vending_orders: orders.map(|o| o.name.clone()),
        translation_token: saved.translation_token.clone(),
        ..Default::default()
    })
}

/// `Era` by name (`ConVar.Server.Era`'s enum).
fn era(name: &str) -> Option<i32> {
    ["None", "Primitive"].iter().position(|e| *e == name).map(|i| i as i32)
}

fn f(v: &Value, k: &str) -> f32 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn i(v: &Value, k: &str) -> i32 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32
}

fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn item(defs: &ItemDefinitions, v: &Value, k: &str) -> Option<i32> {
    let name = v.get(k)?.as_str()?.strip_prefix("item:")?;
    defs.by_name(name).map(|d| d.itemid)
}

fn entry(defs: &ItemDefinitions, e: &Value) -> Option<Entry> {
    let r = e.get("randomDetails")?;
    Some(Entry {
        sell_item: item(defs, e, "sellItem")?,
        sell_item_amount: i(e, "sellItemAmount"),
        sell_item_as_bp: b(e, "sellItemAsBP"),
        currency_item: item(defs, e, "currencyItem")?,
        currency_amount: i(e, "currencyAmount"),
        currency_as_bp: b(e, "currencyAsBP"),
        max_stock: i(e, "maxStock"),
        refill_amount: i(e, "refillAmount"),
        refill_delay: f(e, "refillDelay"),
        random: EntryRandom {
            use_random: b(r, "useRandom"),
            weight: f(r, "weight"),
            min_price: i(r, "minPrice"),
            max_price: i(r, "maxPrice"),
            very_low_price_chance: f(r, "veryLowPriceChance"),
            very_low_price_min: i(r, "veryLowPriceMin"),
            very_low_price_max: i(r, "veryLowPriceMax"),
        },
    })
}

fn orders(defs: &ItemDefinitions, all: &Value, name: &str) -> Option<VendingOrders> {
    let o = all.get(name)?;
    Some(VendingOrders {
        name: name.to_owned(),
        allowed_eras: o.get("AllowedEras").and_then(Value::as_array).map(|a| a.iter().filter_map(|e| era(e.as_str()?)).collect()).unwrap_or_default(),
        orders: o.get("orders").and_then(Value::as_array).map(|a| a.iter().filter_map(|e| entry(defs, e)).collect()).unwrap_or_default(),
    })
}

/// Inserts [`VendingDefs`]; without the file NPC machines keep their saved orders (logged).
pub fn load(world: &mut World, path: &std::path::Path) {
    let json = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let Some(v) = json else {
        tracing::warn!("vending: {} missing or unreadable (task truth) — NPC machines keep their saved orders", path.display());
        world.init_resource::<VendingDefs>();
        return;
    };
    let defs = world.resource::<ItemDefinitions>();
    let all = &v["orders"];
    let mut out = HashMap::new();
    for p in v["prefabs"].as_object().into_iter().flat_map(|m| m.values()) {
        let Some(id) = p.get("prefabID").and_then(Value::as_u64) else { continue };
        let names = p.get("alternativeVendingOrders").and_then(Value::as_array);
        let manifest = p.get("vmoManifest").and_then(Value::as_array);
        let text = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        out.insert(id as u32, NpcDef {
            orders: p.get("vendingOrders").and_then(Value::as_str).and_then(|n| orders(defs, all, n)),
            alternatives: names.into_iter().flatten().filter_map(|n| orders(defs, all, n.as_str()?)).collect(),
            refill_time: f(p, "RefillTime"),
            starting_stock: i(p, "StartingStock"),
            bypass_dynamic_pricing: b(p, "BypassDynamicPricing"),
            shop_name: text("shopName"),
            translation_token: text("translationToken"),
            block_refresh_on_load: b(p, "canRefreshOrders"),
            manifest: manifest.into_iter().flatten().map(|n| orders(defs, all, n.as_str()?)).collect(),
        });
    }
    let names = all.as_object().into_iter().flat_map(|m| m.keys());
    let named = names.filter_map(|n| Some((n.clone(), orders(defs, all, n)?))).collect();
    world.insert_resource(VendingDefs { by_prefab: out, named, delivery_eligible: None });
}
