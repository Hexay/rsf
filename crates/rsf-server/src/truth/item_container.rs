//! `ItemModContainer` and its subclasses: the container an item carries (`Item.contents`).

use serde_json::{Map, Value};

use super::fields::ref_name;

/// Which `ItemModContainer` subclass; only what changes creation is told apart.
#[derive(Debug, Clone, PartialEq)]
pub enum ContainerKind {
    /// `ItemModContainer`, `ItemModContainerRads`, `ItemModBaitContainer`,
    /// `ItemModCassetteContainer`: contents on `OnItemCreated`.
    Plain,
    /// `ItemModContainerArmorSlot`: no contents until `OnVirginItem` rolls a slot count for a
    /// crafter (`CraftedItemsOnly`).
    ArmorSlot { min_slots: i32, max_slots: i32, crafted_only: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContainerDef {
    pub kind: ContainerKind,
    pub capacity: i32,
    pub max_stack_size: i32,
    pub volume: i32,
    /// `containerFlags` (`ItemContainer.Flag` bits).
    pub flags: i32,
    /// `onlyAllowedContents` (`ContentsType` bits; 0 reads as Generic).
    pub allowed_contents: i32,
    /// `onlyAllowedItemType` (shortname): the container's `onlyAllowedItems`.
    pub only_allowed_item: Option<String>,
    /// `ItemModCassetteContainer.CassetteItems` (shortnames): its `SetAllowedItems` override sets
    /// `onlyAllowedItems` to these instead of `onlyAllowedItemType`.
    pub cassette_items: Vec<String>,
    /// `ItemModBaitContainer`: `SetAllowedItems` sets `FishLookup.BaitItems`.
    pub bait: bool,
    /// `availableSlots` (`ItemSlot` bits).
    pub available_slots: Vec<i32>,
    /// `validItemWhitelist` (shortnames): the `canAcceptItem` callback when non-empty.
    pub whitelist: Vec<String>,
    /// `defaultContents`: (shortname, amount), created by `OnVirginItem`.
    pub default_contents: Vec<(String, i32)>,
    /// The mod comes before the `ItemModEntity` in `itemMods`: contents take their uid before
    /// the held entity's. Gotcha: items.json's `components` are sorted, so this needs
    /// `itemModOrder` (dumps since 2026-10-28); older dumps guess from the corpus: weapons with
    /// attachment slots spawn the entity first (2026-10-27 AK), liquid vessels the contents.
    pub before_entity: bool,
}

const KINDS: [&str; 5] = [
    "ItemModContainer",
    "ItemModContainerRads",
    "ItemModBaitContainer",
    "ItemModCassetteContainer",
    "ItemModContainerArmorSlot",
];

fn i(c: &Map<String, Value>, key: &str) -> i32 {
    c.get(key).and_then(Value::as_f64).map_or(0, |x| x as i32)
}

fn names(c: &Map<String, Value>, key: &str) -> Vec<String> {
    c.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|s| ref_name(s).to_owned())
        .collect()
}

/// `[Flags]` enum text (`"ShowSlotsOnIcon, NoBrokenItems"` or `"0"`) through a name table.
fn enum_bits(s: &str, table: &[(&str, i32)]) -> i32 {
    s.split(',')
        .map(str::trim)
        .map(|n| table.iter().find(|(t, _)| *t == n).map_or_else(|| n.parse().unwrap_or(0), |&(_, v)| v))
        .fold(0, |a, b| a | b)
}

/// `ItemContainer.Flag`.
const CONTAINER_FLAGS: [(&str, i32); 11] = [
    ("IsPlayer", 1),
    ("Clothing", 2),
    ("Belt", 4),
    ("SingleType", 8),
    ("IsLocked", 0x10),
    ("ShowSlotsOnIcon", 0x20),
    ("NoBrokenItems", 0x40),
    ("NoItemInput", 0x80),
    ("ContentsHidden", 0x100),
    ("IsArmor", 0x200),
    ("DroppedItemContainer", 0x400),
];

/// `ItemSlot`.
const ITEM_SLOTS: [(&str, i32); 8] = [
    ("None", 1),
    ("Barrel", 2),
    ("Silencer", 4),
    ("Scope", 8),
    ("UnderBarrel", 0x10),
    ("Magazine", 0x20),
    ("Internal", 0x40),
    ("InternalTargeting", 0x80),
];

/// `None` when the item has no container mod. `order`: items.json's `itemModOrder`.
pub fn parse(components: &[Map<String, Value>], order: &[String]) -> Option<ContainerDef> {
    let ty = |c: &Map<String, Value>| c.get("$type").and_then(Value::as_str).unwrap_or_default().to_owned();
    let at = components.iter().position(|c| KINDS.contains(&ty(c).as_str()))?;
    let c = &components[at];
    let pos = |t: &str| order.iter().position(|o| o == t);
    let before_entity = match (pos(&ty(c)), pos("ItemModEntity")) {
        (Some(a), Some(b)) => a < b,
        (Some(_), None) => true,
        _ => c.get("availableSlots").and_then(Value::as_array).is_none_or(Vec::is_empty),
    };
    let kind = if ty(c) == "ItemModContainerArmorSlot" {
        ContainerKind::ArmorSlot {
            min_slots: i(c, "MinSlots"),
            max_slots: i(c, "MaxSlots"),
            crafted_only: c.get("CraftedItemsOnly").and_then(Value::as_bool) != Some(false),
        }
    } else {
        ContainerKind::Plain
    };
    let text = |key: &str| c.get(key).and_then(Value::as_str).unwrap_or_default();
    let slots = c.get("availableSlots").and_then(Value::as_array).into_iter().flatten();
    Some(ContainerDef {
        kind,
        capacity: i(c, "capacity"),
        max_stack_size: i(c, "maxStackSize"),
        volume: i(c, "containerVolume"),
        flags: enum_bits(text("containerFlags"), &CONTAINER_FLAGS),
        allowed_contents: enum_bits(text("onlyAllowedContents"), &[("Generic", 1), ("Liquid", 2)]),
        only_allowed_item: c
            .get("onlyAllowedItemType")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| ref_name(s).to_owned()),
        cassette_items: names(c, "CassetteItems"),
        bait: ty(c) == "ItemModBaitContainer",
        available_slots: slots.filter_map(Value::as_str).map(|s| enum_bits(s, &ITEM_SLOTS)).collect(),
        whitelist: names(c, "validItemWhitelist"),
        default_contents: c
            .get("defaultContents")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|d| {
                let def = d.get("itemDef")?.as_str()?;
                Some((ref_name(def).to_owned(), d.get("amount")?.as_f64()? as i32))
            })
            .collect(),
        before_entity,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_water_jug_and_the_ak() {
        let jug: Vec<Map<String, Value>> = serde_json::from_str(
            r#"[{"$type":"ItemModConsumeContents"},
            {"$type":"ItemModContainerRads","availableSlots":[],"capacity":1,"containerFlags":"SingleType",
             "containerVolume":0,"defaultContents":[{"amount":500.0,"itemDef":"item:water"}],
             "maxStackSize":5000,"onlyAllowedContents":"Liquid","onlyAllowedItemType":null,"validItemWhitelist":[]},
            {"$type":"ItemModEntity"}]"#,
        )
        .unwrap();
        let d = parse(&jug, &[]).unwrap();
        assert_eq!((d.capacity, d.max_stack_size, d.flags, d.allowed_contents), (1, 5000, 8, 2));
        assert_eq!(d.default_contents, vec![("water".to_owned(), 500)]);
        assert!(d.before_entity);
        let order = ["ItemModEntity".to_owned(), "ItemModContainerRads".to_owned()];
        assert!(!parse(&jug, &order).unwrap().before_entity);
        let ak: Vec<Map<String, Value>> = serde_json::from_str(
            r#"[{"$type":"ItemModEntity"},{"$type":"ItemModContainer","capacity":4,
            "availableSlots":["Barrel","Silencer","Scope","UnderBarrel","Magazine","InternalTargeting"],
            "containerFlags":"ShowSlotsOnIcon, NoBrokenItems","onlyAllowedContents":"Generic","defaultContents":[]}]"#,
        )
        .unwrap();
        let d = parse(&ak, &[]).unwrap();
        assert_eq!((d.flags, d.available_slots.clone()), (96, vec![2, 4, 8, 16, 32, 128]));
        assert!(!d.before_entity);
    }

    #[test]
    fn reads_a_cassette_recorders_cassettes() {
        let rec: Vec<Map<String, Value>> = serde_json::from_str(
            r#"[{"$type":"ItemModCassetteContainer","CassetteItems":["item:cassette","item:cassette.medium"],
            "capacity":1,"containerFlags":"SingleType, ShowSlotsOnIcon","onlyAllowedItemType":null}]"#,
        )
        .unwrap();
        assert_eq!(parse(&rec, &[]).unwrap().cassette_items, vec!["cassette", "cassette.medium"]);
    }
}
