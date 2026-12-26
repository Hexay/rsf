//! `ItemBlueprint`s (`blueprints.json`, the `ItemManager.bpList` dump) and
//! `ItemManager.defaultBlueprints`, with the recipe getters vanilla crafts through.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::Resource;
use serde::Deserialize;

use super::blueprint_learn::{Learn, RawLearn};
use super::fields::ref_name;
use super::{ItemDefinition, ItemDefinitions};
use crate::Error;

/// `ItemBlueprint.BlueprintOverride` for `ConVar.Server.Era` `None` (the only era we run).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecipeOverride {
    pub ingredients: Vec<(i32, f32)>,
    pub craft_time: f32,
    pub workbench_level: i32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Blueprint {
    /// `targetItem.itemid`.
    pub itemid: i32,
    /// `ingredients`: (itemid, `startAmount`).
    pub ingredients: Vec<(i32, f32)>,
    pub user_craftable: bool,
    pub workbench_level_required: i32,
    pub time: f32,
    pub amount_to_create: i32,
    pub force_this_craft_time: bool,
    pub needs_steam_item: bool,
    pub require_unlocked_item: Option<i32>,
    pub era_override: Option<RecipeOverride>,
    /// The dump's `GetCraftTime()`, checked against ours in tests.
    pub dumped_craft_time: f32,
}

impl Blueprint {
    /// port: ItemBlueprint.GetRecipeOverride — `None`: the blueprint's own recipe.
    #[crate::probe::hit]
    fn recipe_override(&self) -> Option<&RecipeOverride> {
        self.era_override.as_ref()
    }

    /// port: ItemBlueprint.GetIngredients — no game mode, so the multiplier is 1:
    /// `amount = RoundToInt(startAmount)`.
    #[crate::probe::hit]
    pub fn ingredients(&self) -> Vec<(i32, i32)> {
        let list = match self.recipe_override() {
            Some(o) if !o.ingredients.is_empty() => &o.ingredients,
            _ => &self.ingredients,
        };
        list.iter()
            .map(|&(id, a)| (id, a.round_ties_even() as i32))
            .collect()
    }

    /// port: ItemBlueprint.GetCraftTime
    #[crate::probe::hit]
    pub fn craft_time(&self, target: &ItemDefinition) -> f32 {
        let mut cap = 5.0f32;
        if target.stackable == 1
            || target.holdable
            || target.wearable
            || target.usable
            || target.category == "Construction"
            || target.category == "Traps"
        {
            cap += self.workbench_level_required.max(1) as f32 * 10.0;
        }
        let time = match self.recipe_override() {
            Some(o) if o.craft_time > 0.0 => o.craft_time,
            _ => self.time,
        };
        if self.force_this_craft_time {
            time
        } else {
            cap.min(time)
        }
    }

    /// port: ItemBlueprint.GetWorkbenchLevel
    #[crate::probe::hit]
    pub fn workbench_level(&self) -> i32 {
        match self.recipe_override() {
            Some(o) if o.workbench_level != 0 => o.workbench_level.max(0),
            _ => self.workbench_level_required,
        }
    }
}

/// Every blueprint by target itemid, and `ItemManager.defaultBlueprints`.
#[derive(Resource, Debug, Clone, Default)]
pub struct Blueprints {
    /// `ItemManager.bpList`'s itemids.
    order: Vec<i32>,
    learn: HashMap<i32, Learn>,
    by_item: HashMap<i32, Blueprint>,
    defaults: HashSet<i32>,
    /// Ingredients of the non-craftable blueprints (components) `bpList` leaves out.
    uncraftable: HashMap<i32, Vec<(i32, f32)>>,
    /// Of every item with a blueprint: (`scrapFromRecycle`, `amountToCreate`).
    pub(super) recycle: HashMap<i32, (i32, i32)>,
}

#[derive(Deserialize)]
struct RawAmount {
    #[serde(rename = "itemDef")]
    item_def: Option<String>,
    amount: f32,
}

#[derive(Deserialize)]
struct RawOverride {
    #[serde(rename = "TargetEra")]
    target_era: String,
    #[serde(rename = "Ingredients", default)]
    ingredients: Vec<RawAmount>,
    #[serde(rename = "craftTime", default)]
    craft_time: f32,
    #[serde(rename = "workbenchLevel", default)]
    workbench_level: i32,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "$itemid")]
    itemid: i32,
    #[serde(default)]
    ingredients: Vec<RawAmount>,
    #[serde(rename = "userCraftable", default)]
    user_craftable: bool,
    #[serde(rename = "workbenchLevelRequired", default)]
    workbench_level_required: i32,
    time: f32,
    #[serde(rename = "amountToCreate")]
    amount_to_create: i32,
    #[serde(rename = "ForceThisCraftTime", default)]
    force_this_craft_time: bool,
    #[serde(rename = "NeedsSteamItem", default)]
    needs_steam_item: bool,
    #[serde(rename = "RequireUnlockedItem")]
    require_unlocked_item: Option<String>,
    #[serde(rename = "Overrides", default)]
    overrides: Vec<RawOverride>,
    #[serde(rename = "scrapFromRecycle", default)]
    scrap_from_recycle: i32,
    #[serde(rename = "effectiveCraftTime", default)]
    effective_craft_time: f32,
    #[serde(flatten)]
    learn: RawLearn,
}

#[derive(Deserialize)]
struct RawFile {
    blueprints: Vec<Raw>,
    #[serde(rename = "defaultBlueprints", default)]
    default_blueprints: Vec<i32>,
    #[serde(rename = "itemBlueprints", default)]
    item_blueprints: Vec<RawItemBlueprint>,
}

#[derive(Deserialize)]
struct RawItemBlueprint {
    #[serde(rename = "$itemid")]
    itemid: i32,
    #[serde(default)]
    ingredients: Vec<RawAmount>,
    #[serde(rename = "scrapFromRecycle", default)]
    scrap_from_recycle: i32,
    #[serde(rename = "amountToCreate", default)]
    amount_to_create: i32,
    #[serde(flatten)]
    learn: RawLearn,
}

impl Blueprints {
    /// Ingredient refs (`item:<shortname>`) resolve through `items`; an unknown one fails.
    pub fn from_json(json: &str, items: &ItemDefinitions) -> Result<Self, Error> {
        let raw: RawFile =
            serde_json::from_str(json).map_err(|e| format!("blueprints.json: {e}"))?;
        let item = |r: &Option<String>| -> Result<Option<i32>, Error> {
            let Some(name) = r.as_deref() else {
                return Ok(None);
            };
            items
                .by_name(ref_name(name))
                .map(|d| Some(d.itemid))
                .ok_or_else(|| format!("blueprints.json: unknown item {name}").into())
        };
        let amounts = |list: &[RawAmount]| -> Result<Vec<(i32, f32)>, Error> {
            let mut out = Vec::new();
            for a in list {
                if let Some(id) = item(&a.item_def)? {
                    out.push((id, a.amount));
                }
            }
            Ok(out)
        };
        let (mut by_item, mut order, mut learn) = (HashMap::new(), Vec::new(), HashMap::new());
        let mut recycle = HashMap::new();
        for r in raw.blueprints {
            recycle.insert(r.itemid, (r.scrap_from_recycle, r.amount_to_create));
            order.push(r.itemid);
            learn.insert(r.itemid, r.learn.resolve(&item)?);
            let era_override = match r.overrides.iter().find(|o| o.target_era == "None") {
                Some(o) => Some(RecipeOverride {
                    ingredients: amounts(&o.ingredients)?,
                    craft_time: o.craft_time,
                    workbench_level: o.workbench_level,
                }),
                None => None,
            };
            let bp = Blueprint {
                itemid: r.itemid,
                ingredients: amounts(&r.ingredients)?,
                user_craftable: r.user_craftable,
                workbench_level_required: r.workbench_level_required,
                time: r.time,
                amount_to_create: r.amount_to_create,
                force_this_craft_time: r.force_this_craft_time,
                needs_steam_item: r.needs_steam_item,
                require_unlocked_item: item(&r.require_unlocked_item)?,
                era_override,
                dumped_craft_time: r.effective_craft_time,
            };
            by_item.insert(r.itemid, bp);
        }
        let mut uncraftable = HashMap::new();
        for r in raw.item_blueprints {
            recycle.insert(r.itemid, (r.scrap_from_recycle, r.amount_to_create));
            learn.insert(r.itemid, r.learn.resolve(&item)?);
            uncraftable.insert(r.itemid, amounts(&r.ingredients)?);
        }
        Ok(Self {
            order,
            learn,
            by_item,
            defaults: raw.default_blueprints.into_iter().collect(),
            uncraftable,
            recycle,
        })
    }

    pub fn new(bps: impl IntoIterator<Item = Blueprint>, defaults: &[i32]) -> Self {
        Self {
            by_item: bps.into_iter().map(|b| (b.itemid, b)).collect(),
            defaults: defaults.iter().copied().collect(),
            ..Default::default()
        }
    }

    /// `ItemDefinition.Blueprint`'s learning fields; `None` without a blueprint.
    pub fn learn(&self, itemid: i32) -> Option<&Learn> {
        self.learn.get(&itemid)
    }

    /// `ItemManager.bpList`, in its order.
    pub fn bp_list(&self) -> impl Iterator<Item = &Blueprint> {
        self.order.iter().filter_map(|id| self.by_item.get(id))
    }

    /// `ItemDefinition.Blueprint`'s ingredients: craftable or not (components).
    pub fn item_ingredients(&self, itemid: i32) -> Option<&[(i32, f32)]> {
        self.by_item.get(&itemid).map(|b| b.ingredients.as_slice()).or_else(|| self.uncraftable.get(&itemid).map(Vec::as_slice))
    }

    /// Adds a blueprint the dump lacks (placebake `--extra`); the dump's own wins.
    pub fn insert(&mut self, bp: Blueprint) {
        self.by_item.entry(bp.itemid).or_insert(bp);
    }

    /// port: ItemManager.FindBlueprint
    #[crate::probe::hit]
    pub fn get(&self, itemid: i32) -> Option<&Blueprint> {
        self.by_item.get(&itemid)
    }

    /// `ItemManager.defaultBlueprints` contains `itemid`.
    pub fn is_default(&self, itemid: i32) -> bool {
        self.defaults.contains(&itemid)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Blueprint> {
        self.by_item.values()
    }

    pub fn len(&self) -> usize {
        self.by_item.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_item.is_empty()
    }
}
