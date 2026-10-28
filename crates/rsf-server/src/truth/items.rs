//! `ItemDefinition`s (`items.json`, the `ItemManager.itemList` dump): what the item code reads.

use std::collections::HashMap;

use bevy_ecs::prelude::Resource;
use serde::Deserialize;

use super::Prefabs;
use crate::Error;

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

#[derive(Debug, Clone, Default)]
pub struct ItemDefinition {
    pub itemid: i32,
    pub shortname: String,
    pub stackable: i32,
    pub flags: u32,
    pub item_type: i32,
    /// `condition.max` when `condition.enabled`.
    pub max_condition: Option<f32>,
    /// `ItemModEntity.entityPrefab`: the held entity spawned with the item.
    pub held_entity: Option<u32>,
    /// `ItemModEntity.playerOnlyEntity`: the held entity exists only while a player holds the
    /// item in their inventory (created and killed by `OnParentChanged`).
    pub player_only_entity: bool,
    /// Has an `ItemModWearable`.
    pub wearable: bool,
    /// `ItemModWearable.protectionProperties` / `armorProperties` asset names.
    pub wear_protection: Option<String>,
    pub wear_armor: Option<String>,
    /// `ItemModFoodSpoiling.TotalSpoilTimeHours`.
    pub spoil_hours: Option<f32>,
    /// `ItemDefinition.category` (`ItemCategory` name).
    pub category: String,
    /// `isHoldable`: has an `ItemModEntity`.
    pub holdable: bool,
    /// `isUsable`: has an `ItemModEntity` or an `ItemModConsume`.
    pub usable: bool,
    /// `isRedirectOf`'s itemid.
    pub redirect_of: Option<i32>,
    /// `steamDlc` is set (`ItemBlueprint.NeedsSteamDLC`).
    pub steam_dlc: bool,
    /// `displayName.english`.
    pub display_name: String,
    /// The eat action (`truth::consume`).
    pub consume: Option<Box<super::consume::ConsumeDef>>,
    /// `ItemModConsumable.effects` (medical tools apply them).
    pub consumable: Option<Vec<super::consume::ConsumableEffect>>,
    /// `ItemModProjectile` + its projectile prefab (`truth::projectile`).
    pub ammo: Option<Box<super::projectile::AmmoDef>>,
    /// `ItemModCookable` / `ItemModBurnable` (`truth::base_items`).
    pub base: Option<Box<super::base_items::BaseItemDef>>,
    /// `ItemModContainer` (`truth::item_container`).
    pub container: Option<Box<super::item_container::ContainerDef>>,
    /// Has an `ItemModConsumeContents` (the "consumecontents" command drinks from `contents`).
    pub consume_contents: bool,
    /// `quickDespawn`.
    pub quick_despawn: bool,
    /// `Item.despawnMultiplier`: from `despawnRarity`, else `rarity` (the redirect target's).
    pub despawn_multiplier: i32,
}

impl ItemDefinition {
    pub fn has_flag(&self, f: u32) -> bool {
        self.flags & f != 0
    }
}

#[derive(Resource, Debug, Clone, Default)]
pub struct ItemDefinitions {
    by_id: HashMap<i32, ItemDefinition>,
    by_name: HashMap<String, i32>,
    /// `ItemManager.itemList` order (items.json's), which partial-name lookups scan.
    order: Vec<i32>,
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
    condition: Option<RawCondition>,
    #[serde(default)]
    components: Vec<serde_json::Map<String, serde_json::Value>>,
    #[serde(default)]
    category: String,
    #[serde(rename = "isRedirectOf")]
    is_redirect_of: Option<String>,
    #[serde(rename = "steamDlc", default)]
    steam_dlc: serde_json::Value,
    #[serde(rename = "displayName", default)]
    display_name: String,
    #[serde(default)]
    projectile: serde_json::Value,
    #[serde(rename = "itemModOrder", default)]
    item_mod_order: Vec<String>,
    #[serde(rename = "quickDespawn", default)]
    quick_despawn: bool,
    #[serde(default)]
    rarity: String,
    #[serde(rename = "despawnRarity", default)]
    despawn_rarity: String,
}

/// `Rarity` by name: None 0 … VeryRare 4.
fn rarity(name: &str) -> i32 {
    match name {
        "Common" => 1,
        "Uncommon" => 2,
        "Rare" => 3,
        "VeryRare" => 4,
        _ => 0,
    }
}

/// port: Item.despawnMultiplier (getter) — `despawnRarity`, else `rarity`; `(r - 1) * 4` in 1..=100.
fn despawn_multiplier(r: &Raw) -> i32 {
    let mut v = rarity(&r.despawn_rarity);
    if v == 0 {
        v = rarity(&r.rarity);
    }
    ((v - 1) * 4).clamp(1, 100)
}

#[derive(Deserialize)]
struct RawCondition {
    enabled: bool,
    max: f32,
}

fn kind(c: &serde_json::Map<String, serde_json::Value>) -> &str {
    c.get("$type")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
}

fn wear_ref(
    components: &[serde_json::Map<String, serde_json::Value>],
    key: &str,
) -> Option<String> {
    let c = components.iter().find(|c| kind(c) == "ItemModWearable")?;
    let r = c.get(key)?.as_str().filter(|s| !s.is_empty())?;
    Some(super::fields::ref_name(r).to_owned())
}

impl ItemDefinitions {
    /// Held-entity prefabs resolve through `prefabs`; one that is not an entity prefab fails.
    pub fn from_json(json: &str, prefabs: &Prefabs) -> Result<Self, Error> {
        let raw: Vec<Raw> = serde_json::from_str(json).map_err(|e| format!("items.json: {e}"))?;
        let mut defs = Vec::with_capacity(raw.len());
        let mut redirects = Vec::new();
        for r in raw {
            if let Some(to) = r.is_redirect_of.as_deref() {
                redirects.push((r.itemid, super::fields::ref_name(to).to_owned()));
            }
            let despawn = despawn_multiplier(&r);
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
            for c in r.components.iter().filter(|c| kind(c) == "ItemModEntity") {
                let prefab = c.get("entityPrefab").and_then(serde_json::Value::as_str);
                if let Some(path) = prefab.filter(|p| !p.is_empty()) {
                    held = Some(prefabs.id_of(path).ok_or_else(|| {
                        format!(
                            "items.json {}: held entity {path} is not in entities.json",
                            r.shortname
                        )
                    })?);
                }
            }
            defs.push(ItemDefinition {
                itemid: r.itemid,
                flags: parse_flags(&r.flags),
                item_type: if r.item_type == "Liquid" {
                    contents::LIQUID
                } else {
                    contents::GENERIC
                },
                max_condition: r.condition.filter(|c| c.enabled).map(|c| c.max),
                held_entity: held,
                player_only_entity,
                wearable: has("ItemModWearable"),
                wear_protection: wear_ref(&r.components, "protectionProperties"),
                wear_armor: wear_ref(&r.components, "armorProperties"),
                spoil_hours: r
                    .components
                    .iter()
                    .find(|c| kind(c) == "ItemModFoodSpoiling")
                    .and_then(|c| c.get("TotalSpoilTimeHours")?.as_f64())
                    .map(|h| h as f32),
                consume: super::consume::parse(&r.components).map(Box::new),
                consumable: super::consume::consumable_effects(&r.components),
                ammo: super::projectile::ammo(&r.components, &r.projectile).map(Box::new),
                base: super::base_items::parse(&r.components).map(Box::new),
                container: super::item_container::parse(&r.components, &r.item_mod_order).map(Box::new),
                consume_contents: has("ItemModConsumeContents"),
                quick_despawn: r.quick_despawn,
                despawn_multiplier: despawn,
                stackable: r.stackable,
                shortname: r.shortname,
                category: r.category,
                holdable,
                usable,
                redirect_of: None,
                steam_dlc: !r.steam_dlc.is_null(),
                display_name: r.display_name,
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

    /// port: ItemDefinition.MatchesItemId
    pub fn matches_item_id(&self, def: i32, itemid: i32, redirect_allowed: bool) -> bool {
        def == itemid
            || (redirect_allowed && self.get(def).and_then(|d| d.redirect_of) == Some(itemid))
    }

    pub fn new(defs: impl IntoIterator<Item = ItemDefinition>) -> Self {
        let mut d = Self::default();
        for def in defs {
            d.by_name.insert(def.shortname.clone(), def.itemid);
            d.order.push(def.itemid);
            d.by_id.insert(def.itemid, def);
        }
        d
    }

    /// port: ItemManager.FindDefinitionByPartialName — the exact shortname, else the first in
    /// list order whose shortname contains `name` ignoring case.
    pub fn by_partial_name(&self, name: &str) -> Option<&ItemDefinition> {
        if let Some(def) = self.by_name(name) {
            return Some(def);
        }
        let lower = name.to_lowercase();
        self.order
            .iter()
            .filter_map(|id| self.get(*id))
            .find(|d| d.shortname.to_lowercase().contains(&lower))
    }

    /// port: ItemManager.FindItemDefinition(int)
    pub fn get(&self, itemid: i32) -> Option<&ItemDefinition> {
        self.by_id.get(&itemid)
    }

    /// port: ItemManager.FindItemDefinition(string)
    pub fn by_name(&self, shortname: &str) -> Option<&ItemDefinition> {
        self.by_name
            .get(shortname)
            .and_then(|id| self.by_id.get(id))
    }

    /// `ItemManager.itemList`, in order.
    pub fn iter(&self) -> impl Iterator<Item = &ItemDefinition> {
        self.order.iter().filter_map(|id| self.by_id.get(id))
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A real client NREs in ItemModFoodSpoiling on a food item without `instanceData`
    /// (out/corpus/2026-10-19-ours-gather-realclient-2, eating a mushroom).
    #[test]
    fn food_items_are_created_and_saved_with_spoil_instance_data() {
        let json = r#"[{"itemid":-1962971928,"shortname":"mushroom","stackable":10,
            "components":[{"$type":"ItemModFoodSpoiling","TotalSpoilTimeHours":2.0}]}]"#;
        let defs = ItemDefinitions::from_json(json, &Prefabs::default()).unwrap_or_default();
        let def = defs.by_name("mushroom").cloned().unwrap_or_default();
        let saved = crate::item::save::save_item(&crate::item::Item::new(1, &def, 1, 0));
        assert_eq!(saved.instance_data.map(|d| d.data_float), Some(7200.0));
    }
}
