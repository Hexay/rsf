//! `ItemManager`'s static lookups and creation-time skin redirect, over [`GDef`].

use super::{Effect, GDef};
use rustc_hash::FxHashMap;

/// `ItemManager`'s tables after `Initialize`.
#[derive(Debug, Default)]
pub struct ItemManagerState {
    /// `itemList`, bundle order, duplicates dropped.
    pub item_list: Vec<GDef>,
    /// `itemDictionary`: itemid → index into `item_list`.
    pub by_id: FxHashMap<i32, usize>,
    /// `itemDictionaryByName` (OrdinalIgnoreCase: lowercased keys).
    pub by_name: FxHashMap<String, usize>,
    /// `redirectPerItem`: redirect target itemid → redirecting itemids, in list order.
    pub redirect_per_item: FxHashMap<i32, Vec<i32>>,
    /// `blueprintBaseDef`'s itemid.
    pub blueprint_base: Option<i32>,
    /// Warnings `Debug.LogWarning` printed.
    pub log: Vec<Effect>,
}

/// port: ItemManager.Initialize — the definition tables from the bundle's definitions in order.
/// TODO(exact): blueprints (`itemToBlueprint`, `defaultBlueprints`, `ingredientToBlueprints`),
/// `ItemDefinition.Initialize` and CalculateApartmentItemTaxes. A duplicate shortname throws in
/// vanilla (`Dictionary.Add`); here the first is kept.
#[crate::probe::hit]
pub fn initialize(bundle: Vec<GDef>) -> ItemManagerState {
    let mut s = ItemManagerState::default();
    for def in bundle {
        if let Some(&other) = s.by_id.get(&def.itemid) {
            s.log.push(Effect::Log(format!(
                "Item ID duplicate {} ({}) - have you given your items unique shortnames?",
                def.itemid, def.shortname
            )));
            s.log.push(Effect::Log(format!("Other item is {}", s.item_list[other].shortname)));
            continue;
        }
        s.by_id.insert(def.itemid, s.item_list.len());
        s.by_name.entry(def.shortname.to_lowercase()).or_insert(s.item_list.len());
        s.item_list.push(def);
    }
    for d in &s.item_list {
        if d.shortname.is_empty() {
            s.log.push(Effect::Log(format!("{} has a null short name! id: {}", d.shortname, d.itemid)));
        }
    }
    s.blueprint_base = s.by_name.get("blueprintbase").map(|&i| s.item_list[i].itemid);
    for d in &s.item_list {
        if let Some(r) = d.redirect_of {
            s.redirect_per_item.entry(r).or_default().push(d.itemid);
        }
    }
    s
}

/// port: ItemManager.InvalidateWorkshopSkinCache
/// port: ItemDefinition.InvalidateWorkshopSkinCache — `_skins2 = null` per definition.
#[crate::probe::hit]
pub fn invalidate_workshop_skin_cache(s: &mut ItemManagerState) {
    for d in &mut s.item_list {
        d.skins2 = None;
    }
}

/// port: ItemManager.TrySkinChangeItem — a skin whose `ItemSkin.Redirect` is set swaps the
/// definition and clears the skin. `redirect` = `ItemSkinDirectory.FindByInventoryDefinitionId`
/// → `(skin.id, invItem as ItemSkin → Redirect itemid)`.
#[crate::probe::hit]
pub fn try_skin_change_item(template: &mut Option<i32>, skin: &mut u64, redirect: impl Fn(i32) -> (i32, Option<i32>)) {
    if *skin == 0 {
        return;
    }
    let (id, to) = redirect(*skin as i32);
    if id != 0
        && let Some(t) = to
    {
        *template = Some(t);
        *skin = 0;
    }
}
