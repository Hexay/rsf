//! A truth definition's `itemMods` (`truth::item_mods`) as the item graph's [`ModEntry`]s: the kinds
//! whose server overrides the graph ports, their serialized fields; every other mod is
//! [`ItemModKind::Other`]. A mod on a child GameObject has no dumped component: it is `Other` on
//! its own object (TODO(exact): the dump lacks child-object mods, so their actions don't run).

use bevy_ecs::world::World;
use serde_json::Value;

use crate::item::graph::mods::wearable::Wearable;
use crate::item::graph::mods::{ContainerMod, ItemModKind, ModEntry};
use crate::truth::item_container::{container_flags, contents_type, item_slots};
use crate::truth::item_mods::Component;
use crate::truth::{ItemDefinition, ItemDefinitions, Prefabs, StringPool};
use crate::truth::fields::ref_name;

fn f(c: &Component, k: &str) -> f32 {
    c.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn i(c: &Component, k: &str) -> i32 {
    c.get(k).and_then(Value::as_i64).and_then(|x| i32::try_from(x).ok()).unwrap_or(0)
}

fn b(c: &Component, k: &str) -> bool {
    c.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn s<'c>(c: &'c Component, k: &str) -> &'c str {
    c.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn itemid(w: &World, r: &str) -> Option<i32> {
    w.resource::<ItemDefinitions>().by_name(ref_name(r)).map(|d| d.itemid)
}

fn container(w: &World, c: &Component) -> ContainerMod {
    let list = |k: &str| c.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    ContainerMod {
        capacity: i(c, "capacity"),
        max_stack_size: i(c, "maxStackSize"),
        container_volume: i(c, "containerVolume"),
        container_flags: container_flags(s(c, "containerFlags")),
        only_allowed_contents: contents_type(s(c, "onlyAllowedContents")),
        only_allowed_item_type: Some(s(c, "onlyAllowedItemType")).filter(|r| !r.is_empty()).and_then(|r| itemid(w, r)),
        available_slots: list("availableSlots").iter().filter_map(Value::as_str).map(item_slots).collect(),
        valid_item_whitelist: list("validItemWhitelist").iter().filter_map(Value::as_str).filter_map(|r| itemid(w, r)).collect(),
        default_contents: list("defaultContents")
            .iter()
            .filter_map(|d| Some((itemid(w, d.get("itemDef")?.as_str()?)?, d.get("amount")?.as_f64()? as f32)))
            .collect(),
    }
}

fn kind(w: &World, ty: &str, c: &Component) -> ItemModKind {
    match ty {
        "ItemModBackpack" => ItemModKind::Backpack { container_volume_when_filled: i(c, "containerVolumeWhenFilled") },
        "ItemModBurnable" => ItemModKind::Burnable { fuel_amount: f(c, "fuelAmount") },
        "ItemModCompostable" => ItemModKind::Compostable {
            total_fertilizer_produced: f(c, "TotalFertilizerProduced"),
            bait_value: f(c, "BaitValue"),
        },
        "ItemModCookable" => ItemModKind::Cookable { cook_time: f(c, "cookTime") },
        "ItemModFoodSpoiling" => ItemModKind::FoodSpoiling { total_spoil_time_hours: f(c, "TotalSpoilTimeHours") },
        "ItemModSetFrequency" => ItemModKind::SetFrequency { default_frequency: i(c, "defaultFrequency") },
        // `ItemModSound.Type` has OnAttachToWeapon only
        "ItemModSound" => ItemModKind::Sound { effect: s(c, "effect").to_owned(), action_type: 0 },
        "ItemModEntity" => ItemModKind::Entity {
            entity_prefab: w.resource::<Prefabs>().id_of(s(c, "entityPrefab")).unwrap_or(0),
            default_bone: Some(s(c, "defaultBone")).filter(|b| !b.is_empty()).map_or(0, |b| w.resource::<StringPool>().get(b)),
            player_only_entity: b(c, "playerOnlyEntity"),
            destroy_entity_when_broken: b(c, "destroyEntityWhenBroken"),
        },
        "ItemModContainer" | "ItemModCassetteContainer" => ItemModKind::Container(container(w, c)),
        "ItemModContainerRads" => ItemModKind::ContainerRads(container(w, c)),
        "ItemModBaitContainer" => ItemModKind::BaitContainer(container(w, c)),
        "ItemModContainerArmorSlot" => ItemModKind::ContainerArmorSlot {
            base: container(w, c),
            min_slots: i(c, "MinSlots"),
            max_slots: i(c, "MaxSlots"),
            crafted_items_only: c.get("CraftedItemsOnly").and_then(Value::as_bool) != Some(false),
        },
        // TODO(exact): `targetWearable`'s occupation isn't in truth
        "ItemModWearable" => ItemModKind::Wearable(Wearable { protection: protection(w, c, "protectionProperties"), target: None }),
        _ => ItemModKind::Other(ty.to_owned()),
    }
}

/// A `ProtectionProperties` reference's amounts; None for null or an unknown asset.
pub(super) fn protection(w: &World, c: &Component, k: &str) -> Option<Vec<f32>> {
    let name = Some(s(c, k)).filter(|r| !r.is_empty())?;
    let p = w.get_resource::<crate::truth::Protections>()?.get(ref_name(name))?;
    Some(p.0.to_vec())
}

/// `d`'s `itemMods`: the definition's own on object 0, each child-object one on its own.
pub(super) fn mods(w: &World, d: &ItemDefinition) -> Vec<ModEntry> {
    // StringPool.Get is a probe hit: building the definition isn't part of the call
    let _quiet = crate::probe::muted();
    (d.mods.iter().enumerate())
        .map(|(k, m)| match &m.component {
            Some(c) => ModEntry { object: 0, kind: kind(w, &m.kind, c) },
            None => ModEntry { object: k as u32 + 1, kind: ItemModKind::Other(m.kind.clone()) },
        })
        .collect()
}

/// `ItemModArmorInsert`'s `(SpeedReduction, protectionProperties.amounts)`.
pub(super) fn armor_insert(w: &World, d: &ItemDefinition) -> Option<(f32, Option<Vec<f32>>)> {
    let c = d.mods.iter().filter(|m| m.kind == "ItemModArmorInsert").find_map(|m| m.component.as_ref())?;
    Some((f(c, "SpeedReduction"), protection(w, c, "protectionProperties")))
}
