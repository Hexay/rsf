//! Item definitions from the client install: every `*.item.prefab` root carries an
//! `ItemDefinition` plus `ItemMod*` components; `ItemModEntity.entityPrefab` (a GameObjectRef
//! guid) names the held entity prefab, whose root `BaseMelee` (or a subclass) gives the swing.

use crate::behaviour::{self, Behaviour};
use crate::catalog::Catalog;
use crate::localization::Phrases;
use crate::object::Value;
use crate::resolve::{Located, Resolver};
use std::collections::HashMap;
use std::io;

/// `ItemCategory` names by enum value.
pub const CATEGORIES: &[&str] = &[
    "Weapon",
    "Construction",
    "Items",
    "Resources",
    "Attire",
    "Tool",
    "Medical",
    "Food",
    "Ammunition",
    "Traps",
    "Misc",
    "All",
    "Common",
    "Component",
    "Search",
    "Favourite",
    "Electrical",
    "Fun",
];

const ITEM_SUFFIX: &str = ".item.prefab";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeleeDef {
    pub repeat_delay: f32,
    pub max_distance: f32,
    pub attack_radius: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemDef {
    pub itemid: i32,
    pub shortname: String,
    /// English `displayName`; see [`Phrases::english`].
    pub display_name: String,
    /// `ItemCategory` value; see [`CATEGORIES`].
    pub category: i32,
    pub stackable: i32,
    /// Held entity prefab path (`ItemModEntity.entityPrefab`), lowercase.
    pub held_prefab: Option<String>,
    /// From the held prefab's root `BaseMelee`.
    pub melee: Option<MeleeDef>,
}

#[derive(Debug, Default)]
pub struct ItemDefs {
    by_id: HashMap<i32, ItemDef>,
    skipped: Vec<String>,
}

impl ItemDefs {
    /// Reads every item prefab the catalog names. An item prefab that fails to read is skipped
    /// and listed in [`ItemDefs::skipped`].
    pub fn load<B: AsRef<[u8]>>(res: &Resolver<'_, B>, catalog: &Catalog<'_>) -> io::Result<Self> {
        let mut out = Self::default();
        let phrases = Phrases::load_english(res).unwrap_or_else(|e| {
            out.skipped
                .push(format!("english phrases (using legacyEnglish): {e}"));
            Phrases::default()
        });
        let mut melee_of: HashMap<String, Option<MeleeDef>> = HashMap::new();
        for (path, at) in catalog
            .entries
            .iter()
            .filter(|(p, _)| p.ends_with(ITEM_SUFFIX))
        {
            let item = match item_prefab(res, catalog, &phrases, *at, &mut melee_of) {
                Ok(Some(item)) => item,
                Ok(None) => continue,
                Err(e) => {
                    out.skipped.push(format!("{path}: {e}"));
                    continue;
                }
            };
            out.by_id.entry(item.itemid).or_insert(item);
        }
        if out.by_id.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no ItemDefinition in any {ITEM_SUFFIX}"),
            ));
        }
        Ok(out)
    }

    pub fn get(&self, itemid: i32) -> Option<&ItemDef> {
        self.by_id.get(&itemid)
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &ItemDef> {
        self.by_id.values()
    }

    /// Item prefabs that failed to read, with the reason.
    pub fn skipped(&self) -> &[String] {
        &self.skipped
    }
}

fn class_is(b: &Behaviour<'_>, class: &str) -> bool {
    b.script.rsplit('.').next() == Some(class)
}

/// One item prefab root; `None` when it has no readable `ItemDefinition`.
fn item_prefab<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    catalog: &Catalog<'_>,
    phrases: &Phrases,
    at: Located<'_>,
    melee_of: &mut HashMap<String, Option<MeleeDef>>,
) -> io::Result<Option<ItemDef>> {
    let comps = behaviour::on_game_object(res, at)?;
    let Some(def) = comps.iter().find(|b| class_is(b, "ItemDefinition")) else {
        return Ok(None);
    };
    let Some(mut item) = item_def(&behaviour::fields(res, def.at)?, phrases) else {
        return Ok(None);
    };
    if let Some(e) = comps.iter().find(|b| class_is(b, "ItemModEntity")) {
        let v = behaviour::fields(res, e.at)?;
        item.held_prefab = entity_guid(&v).and_then(|g| catalog.manifest.path_of(g));
    }
    if let Some(held) = &item.held_prefab {
        item.melee = match melee_of.get(held) {
            Some(m) => *m,
            None => {
                let m = held_melee(res, catalog, held)?;
                melee_of.insert(held.clone(), m);
                m
            }
        };
    }
    Ok(Some(item))
}

/// The first root MonoBehaviour of `path` carrying the `BaseMelee` fields.
fn held_melee<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    catalog: &Catalog<'_>,
    path: &str,
) -> io::Result<Option<MeleeDef>> {
    let Some(at) = catalog.find(path) else {
        return Ok(None);
    };
    for b in behaviour::on_game_object(res, at)? {
        if let Some(m) = melee_def(&behaviour::fields(res, b.at)?) {
            return Ok(Some(m));
        }
    }
    Ok(None)
}

/// `ItemDefinition` fields; `None` when a required field is missing.
pub fn item_def(v: &Value<'_>, phrases: &Phrases) -> Option<ItemDef> {
    let int = |k: &str| v.get(k)?.as_i64().map(|i| i as i32);
    Some(ItemDef {
        itemid: int("itemid")?,
        shortname: v.get("shortname")?.as_str()?.to_string(),
        display_name: v
            .get("displayName")
            .and_then(|p| phrases.english(p))
            .unwrap_or_default()
            .to_string(),
        category: int("category")?,
        stackable: int("stackable")?,
        held_prefab: None,
        melee: None,
    })
}

/// `BaseMelee` swing fields (`repeatDelay` is inherited from `AttackEntity`); `None` unless all
/// three are present, which no other held-entity class has.
pub fn melee_def(v: &Value<'_>) -> Option<MeleeDef> {
    let f = |k: &str| v.get(k)?.as_f64().map(|x| x as f32);
    Some(MeleeDef {
        repeat_delay: f("repeatDelay")?,
        max_distance: f("maxDistance")?,
        attack_radius: f("attackRadius")?,
    })
}

/// `ItemModEntity.entityPrefab.guid`, when set.
pub fn entity_guid<'v>(v: &'v Value<'_>) -> Option<&'v str> {
    v.path("entityPrefab.guid")
        .and_then(Value::as_str)
        .filter(|g| !g.is_empty())
}

#[cfg(test)]
#[path = "tests/items.rs"]
mod tests;
