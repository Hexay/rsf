//! `ItemDefinition.Blueprint` as a recycler reads it, the non-craftable ones (`itemBlueprints`) too.

use serde::Deserialize;

use super::blueprints::{Blueprint, Blueprints};
use crate::math::cast::f32_i32;

#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct RawRecycle {
    #[serde(rename = "scrapFromRecycle", default)]
    scrap: i32,
    #[serde(rename = "RecycleStat", default)]
    stat: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recycled {
    /// `scrapFromRecycle`.
    pub scrap: i32,
    /// `RecycleStat`, mostly empty.
    pub stat: String,
    pub amount_to_create: i32,
    /// `GetIngredients()`: (itemid, amount).
    pub ingredients: Vec<(i32, i32)>,
}

impl Blueprints {
    /// `None`: the item has no blueprint.
    pub fn recycled(&self, itemid: i32) -> Option<Recycled> {
        let (raw, amount_to_create) = self.recycle.get(&itemid)?;
        let own = || self.item_ingredients(itemid).into_iter().flatten().map(|&(id, a)| (id, f32_i32(a.round_ties_even()))).collect();
        let ingredients = self.get(itemid).map_or_else(own, Blueprint::ingredients);
        Some(Recycled { scrap: raw.scrap, stat: raw.stat.clone().unwrap_or_default(), amount_to_create: *amount_to_create, ingredients })
    }
}
