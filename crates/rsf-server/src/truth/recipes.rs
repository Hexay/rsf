//! `RecipeList`s and their `Recipe`s (`scriptables.json`).

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::fields::ref_name;
use super::scriptables::Scriptables;
use super::{ItemDefinition, ItemDefinitions};
use crate::Error;

#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    /// `ProducedItem`; `None`: none.
    pub product: Option<i32>,
    pub product_count: i32,
    pub queue_multiple: bool,
    pub requires_blueprint: bool,
    /// (itemid, `Count`).
    pub ingredients: Vec<(i32, i32)>,
    pub duration: f32,
}

#[derive(Deserialize)]
struct RawList {
    #[serde(rename = "Recipes")]
    recipes: Vec<String>,
    #[serde(rename = "AdditionalRecipeLists")]
    additional: Vec<String>,
}

#[derive(Deserialize)]
struct RawIngredient {
    #[serde(rename = "Ingredient")]
    item: String,
    #[serde(rename = "Count")]
    count: i32,
}

#[derive(Deserialize)]
struct RawRecipe {
    #[serde(rename = "ProducedItem")]
    product: Option<String>,
    #[serde(rename = "ProducedItemCount")]
    product_count: i32,
    #[serde(rename = "CanQueueMultiple")]
    queue_multiple: bool,
    #[serde(rename = "RequiresBlueprint")]
    requires_blueprint: bool,
    #[serde(rename = "Ingredients")]
    ingredients: Vec<RawIngredient>,
    #[serde(rename = "MixingDuration")]
    duration: f32,
}

fn object<T: DeserializeOwned>(s: &Scriptables, name: &str) -> Result<T, Error> {
    let v = s.get(name).ok_or_else(|| format!("scriptables.json: no {name} (rerun task truth)"))?;
    serde_json::from_value(v.clone().into()).map_err(|e| format!("scriptables.json: {name}: {e}").into())
}

/// port: RecipeList.get_AllRecipes — its own, then the additional lists' own.
#[crate::probe::hit]
pub fn all_recipes(s: &Scriptables, items: &ItemDefinitions, list: &str) -> Result<Vec<Recipe>, Error> {
    let top: RawList = object(s, list)?;
    let mut names = top.recipes;
    for more in &top.additional {
        names.extend(object::<RawList>(s, more)?.recipes);
    }
    names.iter().map(|n| recipe(s, items, n)).collect()
}

fn recipe(s: &Scriptables, items: &ItemDefinitions, name: &str) -> Result<Recipe, Error> {
    let r: RawRecipe = object(s, name)?;
    let item = |i: &str| -> Result<i32, Error> {
        let def: Option<&ItemDefinition> = items.by_name(ref_name(i));
        Ok(def.ok_or_else(|| format!("scriptables.json: {name}: unknown item {i}"))?.itemid)
    };
    Ok(Recipe {
        product: r.product.as_deref().map(item).transpose()?,
        product_count: r.product_count,
        queue_multiple: r.queue_multiple,
        requires_blueprint: r.requires_blueprint,
        ingredients: r.ingredients.iter().map(|i| Ok((item(&i.item)?, i.count))).collect::<Result<_, Error>>()?,
        duration: r.duration,
    })
}

/// port: RecipeDictionary.GetMatchingRecipeAndQuantity — `ordered`: (itemid, amount). No game
/// mode, so an ingredient's count is its own (`GetIngredientCount`).
#[crate::probe::hit]
pub fn matching(recipes: &[Recipe], ordered: &[(i32, i32)]) -> Option<(usize, i32)> {
    if ordered.is_empty() {
        return None;
    }
    let (at, r) = recipes.iter().enumerate().find(|(_, r)| {
        r.ingredients.len() == ordered.len() && r.ingredients.iter().zip(ordered).all(|(&(id, n), &(item, amount))| id == item && amount >= n)
    })?;
    let quantity = r.ingredients.iter().zip(ordered).map(|(&(_, n), &(_, amount))| amount / n.max(1)).min()?;
    Some((at, if r.queue_multiple { quantity } else { quantity.min(1) }))
}
