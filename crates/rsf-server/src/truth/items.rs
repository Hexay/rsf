//! `ItemDefinition`s (`items.json`, the `ItemManager.itemList` dump): what the item code reads.

use std::collections::HashMap;

use bevy_ecs::prelude::Resource;
use rustc_hash::FxHashMap;
use serde::Deserialize;

use super::Prefabs;
use super::item_mods::{kind, mod_ref, mod_value, wear_ref};
use crate::Error;

#[path = "items_lookup.rs"]
mod lookup;

/// `ItemDefinition.Flag`.
pub mod def_flags {
    pub const NO_DROPPING: u32 = 1;
    pub const NOT_STRAIGHT_TO_BELT: u32 = 2;
    pub const NOT_ALLOWED_IN_BELT: u32 = 4;
    pub const BACKPACK: u32 = 8;
    pub const PRIORITIZE_BELT: u32 = 0x10;
}

/// `ItemContainer.ContentsType` (`ItemDefinition.itemType`).
pub mod contents {
    pub const GENERIC: i32 = 1;
    pub const LIQUID: i32 = 2;
}

#[path = "item_def.rs"]
mod def;
pub use def::ItemDefinition;

#[derive(Resource, Debug, Clone, Default)]
pub struct ItemDefinitions {
    by_id: FxHashMap<i32, ItemDefinition>,
    by_name: HashMap<String, i32>,
    /// `ItemManager.itemList` order (items.json's `itemListIndex`), which partial-name lookups scan.
    order: Vec<i32>,
    /// Keyed by item, so kept with them (`truth::parse` fills it from components.json).
    pub hotspot_bypass: super::gather_items::HotspotBypass,
    /// clothingmovement.json (`ItemModWearable.movementProperties`); empty = no file.
    pub clothing_movement: super::clothing_movement::ClothingMovements,
    /// itemloot.json; empty = no file.
    pub item_loot: super::item_loot::ItemLoots,
}

#[derive(Deserialize)]
struct Raw {
    itemid: i32,
    shortname: String,
    stackable: i32,
    #[serde(default)]
    flags: String,
    #[serde(rename = "itemType", default)]
    item_type: String,
    #[serde(rename = "amountType", default)]
    amount_type: String,
    condition: Option<RawCondition>,
    #[serde(default)]
    components: Vec<serde_json::Map<String, serde_json::Value>>,
    #[serde(default)]
    category: String,
    #[serde(rename = "Traits", default)]
    traits: String,
    #[serde(rename = "isRedirectOf")]
    is_redirect_of: Option<String>,
    #[serde(default)]
    hidden: bool,
    #[serde(rename = "supportsAccessories", default)]
    supports_accessories: bool,
    #[serde(rename = "treatAsComponentForRepairs", default)]
    treat_as_component: bool,
    #[serde(rename = "steamDlc", default)]
    steam_dlc: serde_json::Value,
    #[serde(rename = "displayName", default)]
    display_name: String,
    #[serde(default)]
    projectile: serde_json::Value,
    #[serde(rename = "itemModOrder", default)]
    item_mod_order: Vec<String>,
    #[serde(rename = "occupySlots", default)]
    occupy_slots: String,
    #[serde(rename = "quickDespawn", default)]
    quick_despawn: bool,
    #[serde(default)]
    rarity: String,
    #[serde(rename = "despawnRarity", default)]
    despawn_rarity: String,
    #[serde(rename = "itemListIndex")]
    item_list_index: Option<usize>,
    #[serde(rename = "AlignWorldModelOnDrop", default)]
    align_on_drop: bool,
    #[serde(rename = "WorldModelDropOffset", default)]
    drop_offset: serde_json::Value,
    #[serde(rename = "worldModelPrefab", default)]
    world_model_prefab: Option<String>,
    #[serde(rename = "worldModelOverrides", default)]
    world_model_overrides: Option<Vec<RawOverride>>,
    #[serde(default)]
    volume: i32,
}

#[derive(Deserialize)]
struct RawOverride {
    #[serde(rename = "minStackSize")]
    min_stack_size: i32,
    #[serde(rename = "worldModel", default)]
    world_model: Option<String>,
}

/// A world model path's pooled id; 0 for none (an invalid `GameObjectRef`).
fn world_model_id(item: &str, path: Option<&str>, pool: &HashMap<String, u32>) -> Result<u32, Error> {
    match path.filter(|p| !p.is_empty()) {
        None => Ok(0),
        Some(p) => pool.get(&p.to_ascii_lowercase()).copied().ok_or_else(|| format!("items.json {item}: world model {p} is not in stringpool.json").into()),
    }
}

#[derive(Deserialize)]
struct RawCondition {
    enabled: bool,
    max: f32,
    #[serde(default)]
    repairable: bool,
    #[serde(rename = "maintainMaxCondition", default)]
    maintain_max: bool,
    #[serde(rename = "breakEffect", default)]
    break_effect: Option<String>,
    #[serde(rename = "foundCondition")]
    found: Option<RawFound>,
}

#[derive(Deserialize, Clone, Copy)]
struct RawFound {
    #[serde(rename = "fractionMin")]
    min: f32,
    #[serde(rename = "fractionMax")]
    max: f32,
}

impl ItemDefinitions {
    /// Held-entity prefabs resolve through `prefabs`, world models through `pool`; a miss fails.
    pub fn from_json(json: &str, prefabs: &Prefabs, pool: &HashMap<String, u32>) -> Result<Self, Error> {
        let mut raw: Vec<Raw> = serde_json::from_str(json).map_err(|e| format!("items.json: {e}"))?;
        // Dumps before 2026-11-05 lack the index: itemid order stands in.
        if raw.iter().all(|r| r.item_list_index.is_some()) {
            raw.sort_by_key(|r| r.item_list_index);
        }
        let mut defs = Vec::with_capacity(raw.len());
        let mut redirects = Vec::new();
        for r in raw {
            if let Some(to) = r.is_redirect_of.as_deref() {
                redirects.push((r.itemid, super::fields::ref_name(to).to_owned()));
            }
            let despawn = super::rarity::despawn_multiplier(&r.despawn_rarity, &r.rarity);
            let has = |t: &str| r.components.iter().any(|c| kind(c) == t);
            let holdable = has("ItemModEntity");
            let usable = holdable || has("ItemModConsume");
            let mut held = None;
            let player_only_entity = r.components.iter().any(|c| {
                kind(c) == "ItemModEntity"
                    && c.get("playerOnlyEntity")
                        .and_then(serde_json::Value::as_bool)
                        == Some(true)
            });
            // The first ItemModEntity's OnItemCreated sets the held entity; later ones see it set
            // (the mobile phone's second one names building_planner.entity).
            for c in r.components.iter().filter(|c| kind(c) == "ItemModEntity") {
                let prefab = c.get("entityPrefab").and_then(serde_json::Value::as_str);
                if let Some(path) = prefab.filter(|p| !p.is_empty()) {
                    held = Some(prefabs.id_of(path).ok_or_else(|| {
                        format!(
                            "items.json {}: held entity {path} is not in entities.json",
                            r.shortname
                        )
                    })?);
                    break;
                }
            }
            let base = super::base_items::parse(&r.components);
            let world_model = world_model_id(&r.shortname, r.world_model_prefab.as_deref(), pool)?;
            let world_model_overrides = (r.world_model_overrides.iter().flatten())
                .map(|o| world_model_id(&r.shortname, o.world_model.as_deref(), pool))
                .collect::<Result<Vec<u32>, Error>>()?;
            defs.push(ItemDefinition {
                itemid: r.itemid,
                flags: parse_flags(&r.flags),
                item_type: if r.item_type == "Liquid" {
                    contents::LIQUID
                } else {
                    contents::GENERIC
                },
                genetics: r.amount_type == "Genetics",
                max_condition: r.condition.as_ref().filter(|c| c.enabled).map(|c| c.max),
                condition_max: r.condition.as_ref().map_or(0.0, |c| c.max),
                repairable: r.condition.as_ref().is_some_and(|c| c.repairable),
                maintain_max_condition: r.condition.as_ref().is_some_and(|c| c.maintain_max),
                break_effect: r.condition.as_ref().and_then(|c| c.break_effect.clone()).filter(|p| !p.is_empty()),
                found_condition: r.condition.as_ref().and_then(|c| c.found).map_or((1.0, 1.0), |f| (f.min, f.max)),
                held_entity: held,
                player_only_entity,
                // TODO: InstrumentTool.UsableByAutoTurrets
                turret_weapon: held.and_then(|h| prefabs.get(h)?.fields.projectile.as_ref()).is_some_and(|w| w.usable_by_turret),
                wearable: has("ItemModWearable"),
                shield: has("ItemModShield"),
                wear_protection: wear_ref(&r.components, "protectionProperties"),
                wear_armor: wear_ref(&r.components, "armorProperties"),
                wear: super::wear::parse(&r.components),
                insert_speed: super::wear::insert_speed(&r.components),
                spoil_hours: mod_value(&r.components, "ItemModFoodSpoiling", "TotalSpoilTimeHours")
                    .and_then(serde_json::Value::as_f64)
                    .map(|h| h as f32),
                spoil_item: mod_ref(&r.components, "ItemModFoodSpoiling", "SpoilItem"),
                default_frequency: mod_value(&r.components, "ItemModSetFrequency", "defaultFrequency")
                    .and_then(serde_json::Value::as_i64)
                    .and_then(|v| i32::try_from(v).ok()),
                consume: super::consume::parse(&r.components).map(Box::new),
                consumable: super::consume::consumable_effects(&r.components),
                consumable_modifiers: super::consume::consumable_modifiers(&r.components),
                chicken_coop_food: super::consume::chicken_coop_food(&r.components),
                biofuel: rsf_io::biofuel::food(&r.category, &r.components),
                ammo: super::projectile::ammo(&r.components, &r.projectile).map(Box::new),
                created_cook_time: super::base_items::created_cook_time(
                    &r.components,
                    &r.item_mod_order,
                    base.as_ref().and_then(|b| b.cookable.as_ref()),
                ),
                base: base.map(Box::new),
                container: super::item_container::parse(&r.components, &r.item_mod_order).map(Box::new),
                mods: super::item_mods::ordered(&r.components, &r.item_mod_order),
                occupy_slots: super::item_container::item_slots(&r.occupy_slots),
                consume_contents: has("ItemModConsumeContents"),
                volume: r.volume,
                quick_despawn: r.quick_despawn,
                despawn_multiplier: despawn,
                attach_effect: mod_ref(&r.components, "ItemModSound", "effect"),
                parachute: mod_ref(&r.components, "ItemModParachute", "ParachuteVehiclePrefab"),
                default_bone: mod_ref(&r.components, "ItemModEntity", "defaultBone"),
                workbench_upgrade: super::workbench_upgrade::parse(&r.components).map(Box::new),
                associated: super::associated::parse(&r.components, prefabs),
                world_model_sizes: r.world_model_overrides.iter().flatten().map(|o| o.min_stack_size).collect(),
                world_model,
                world_model_overrides,
                drop_align: r.align_on_drop.then(|| ["x", "y", "z"].map(|k| r.drop_offset[k].as_f64().unwrap_or(0.0) as f32)),
                bait: r.components.iter().any(|c| {
                    kind(c) == "ItemModCompostable"
                        && c.get("BaitValue").and_then(serde_json::Value::as_f64).is_some_and(|v| v > 0.0)
                }),
                compostable: super::fishable::component(&r.components, "ItemModCompostable"),
                fishable: super::fishable::component(&r.components, "ItemModFishable").map(std::sync::Arc::new),
                fish_mount_index: r
                    .components
                    .iter()
                    .find(|c| kind(c) == "ItemModFishable")
                    .and_then(|c| i32::try_from(c.get("FishMountIndex")?.as_i64()?).ok()),
                vehicle_module: r
                    .components
                    .iter()
                    .find(|c| kind(c) == "ItemModVehicleModule")
                    .and_then(|c| prefabs.id_of(c.get("entityPrefab")?.as_str()?)),
                vehicle_module_name: r
                    .components
                    .iter()
                    .find(|c| kind(c) == "ItemModVehicleModule")
                    .and_then(|c| Some(c.get("$name")?.as_str()?.to_owned())),
                engine_item: r.components.iter().find(|c| kind(c) == "ItemModEngineItem").and_then(|c| {
                    Some((c.get("engineItemType")?.as_str()?.to_owned(), c.get("tier")?.as_i64()? as i32))
                }),
                keycard_level: r
                    .components
                    .iter()
                    .find(|c| kind(c) == "ItemModKeycard")
                    .and_then(|c| c.get("accessLevel")?.as_i64())
                    .unwrap_or(0) as i32,
                chassis_sockets: r
                    .components
                    .iter()
                    .find(|c| kind(c) == "ItemModVehicleChassis")
                    .and_then(|c| Some(c.get("socketsTaken")?.as_i64()? as i32)),
                hab_equipment: super::hab_equipment::parse_item(&r.components, prefabs),
                catapult_boulder: super::catapult::parse_boulder(&r.components, prefabs).map(Box::new),
                animal_equipment: super::horse::parse_equipment(&r.components),
                stackable: r.stackable,
                shortname: r.shortname,
                repair_as_component: r.category == "Component" || r.treat_as_component,
                category: r.category,
                holdable,
                usable,
                redirect_of: None,
                hidden: r.hidden,
                supports_accessories: r.supports_accessories,
                research_cost: super::rarity::research_cost(&r.rarity),
                steam_dlc: !r.steam_dlc.is_null(),
                display_name: r.display_name,
                meat: r.traits.split(',').any(|t| t.trim() == "Meat"),
            });
        }
        let mut out = Self::new(defs);
        for (id, to) in redirects {
            let to = out.by_name.get(&to).copied();
            let mult = to.and_then(|t| out.by_id.get(&t)).map(|d| d.despawn_multiplier);
            if let Some(def) = out.by_id.get_mut(&id) {
                def.redirect_of = to;
                def.despawn_multiplier = mult.unwrap_or(def.despawn_multiplier);
            }
        }
        Ok(out)
    }
}

/// The dump writes `[Flags]` enums as `"0"` or comma-separated names.
fn parse_flags(s: &str) -> u32 {
    s.split(',')
        .map(str::trim)
        .map(|f| match f {
            "NoDropping" => def_flags::NO_DROPPING,
            "NotStraightToBelt" => def_flags::NOT_STRAIGHT_TO_BELT,
            "NotAllowedInBelt" => def_flags::NOT_ALLOWED_IN_BELT,
            "Backpack" => def_flags::BACKPACK,
            "PrioritizeBelt" => def_flags::PRIORITIZE_BELT,
            n => n.parse().unwrap_or(0),
        })
        .fold(0, |a, b| a | b)
}
