//! The item mods ovens read: `ItemModCookable` (as `CookableItemInfo`) and `ItemModBurnable`.

use serde_json::{Map, Value};

use super::fields::ref_name;

/// `CookableItemInfo` of an `ItemModCookable`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cookable {
    /// `becomeOnCooked` (shortname).
    pub become_on_cooked: Option<String>,
    pub cook_time: f32,
    pub amount_of_become: f32,
    pub low_temp: i32,
    pub high_temp: i32,
    pub set_cooking_flag: bool,
}

impl Cookable {
    /// port: CookableItemInfo.CanBeCookedByAtTemperature
    #[crate::probe::hit]
    pub fn can_be_cooked_at(&self, temperature: f32) -> bool {
        temperature > self.low_temp as f32 && temperature < self.high_temp as f32
    }
}

/// `ItemModBurnable`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Burnable {
    pub fuel_amount: f32,
    /// `byproductItem` (shortname).
    pub byproduct_item: Option<String>,
    pub byproduct_amount: i32,
    pub byproduct_chance: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BaseItemDef {
    pub cookable: Option<Cookable>,
    pub burnable: Option<Burnable>,
    /// `ItemModCompostable.TotalFertilizerProduced`
    pub compost: Option<f32>,
}

fn f(c: &Map<String, Value>, key: &str, default: f32) -> f32 {
    c.get(key).and_then(Value::as_f64).map_or(default, |x| x as f32)
}

fn item(c: &Map<String, Value>, key: &str) -> Option<String> {
    c.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(|r| ref_name(r).to_owned())
}

/// `Server.composterUpdateInterval` (default).
const COMPOSTER_UPDATE_INTERVAL: f32 = 300.0;

/// `cookTimeLeft` after `Item.OnItemCreated`, which runs the mods in `itemMods` order (`order`;
/// the components' order in dumps without it): ItemModCookable sets its `cookTime`,
/// ItemModCompostable with fertilizer `composterUpdateInterval` — raw meat ends at the latter.
pub fn created_cook_time(components: &[Map<String, Value>], order: &[String], cookable: Option<&Cookable>) -> f32 {
    let kind = |c: &Map<String, Value>| c.get("$type").and_then(Value::as_str).unwrap_or_default().to_owned();
    let order: Vec<String> = if order.is_empty() { components.iter().map(kind).collect() } else { order.to_vec() };
    let compostable = components
        .iter()
        .find(|c| kind(c) == "ItemModCompostable")
        .is_some_and(|c| f(c, "TotalFertilizerProduced", 0.2) > 0.0);
    order.iter().fold(0.0, |t, m| match m.as_str() {
        "ItemModCookable" => cookable.map_or(t, |c| c.cook_time),
        "ItemModCompostable" if compostable => COMPOSTER_UPDATE_INTERVAL,
        _ => t,
    })
}

/// `None` when the item has neither mod.
pub fn parse(components: &[Map<String, Value>]) -> Option<BaseItemDef> {
    let of = |t: &str| {
        components
            .iter()
            .find(|c| c.get("$type").and_then(Value::as_str) == Some(t))
    };
    let cookable = of("ItemModCookable").map(|c| Cookable {
        become_on_cooked: item(c, "becomeOnCooked"),
        cook_time: f(c, "cookTime", 30.0),
        amount_of_become: f(c, "amountOfBecome", 1.0),
        low_temp: f(c, "lowTemp", 0.0) as i32,
        high_temp: f(c, "highTemp", 0.0) as i32,
        set_cooking_flag: c.get("setCookingFlag").and_then(Value::as_bool) == Some(true),
    });
    let burnable = of("ItemModBurnable").map(|c| Burnable {
        fuel_amount: f(c, "fuelAmount", 10.0),
        byproduct_item: item(c, "byproductItem"),
        byproduct_amount: f(c, "byproductAmount", 1.0) as i32,
        byproduct_chance: f(c, "byproductChance", 0.5),
    });
    let compost = of("ItemModCompostable").map(|c| f(c, "TotalFertilizerProduced", 0.2));
    (cookable.is_some() || burnable.is_some() || compost.is_some()).then_some(BaseItemDef {
        cookable,
        burnable,
        compost,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_last_cook_time_mod_in_item_mod_order_sets_a_new_items_cook_time() {
        let comps = |fert: f64| -> Vec<Map<String, Value>> {
            [json!({"$type": "ItemModCookable", "cookTime": 2.0}), json!({"$type": "ItemModCompostable", "TotalFertilizerProduced": fert})]
                .into_iter()
                .map(|v| v.as_object().unwrap().clone())
                .collect()
        };
        let cookable = parse(&comps(0.3)).and_then(|b| b.cookable);
        let order = |o: &[&str]| o.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let raw_meat = order(&["ItemModCookable", "ItemModCompostable"]);
        let honeycomb = order(&["ItemModCompostable", "ItemModCookable"]);
        assert_eq!(created_cook_time(&comps(0.3), &raw_meat, cookable.as_ref()), 300.0);
        assert_eq!(created_cook_time(&comps(0.3), &honeycomb, cookable.as_ref()), 2.0);
        assert_eq!(created_cook_time(&comps(0.0), &raw_meat, cookable.as_ref()), 2.0);
        assert_eq!(created_cook_time(&comps(0.3)[1..], &order(&["ItemModCompostable"]), None), 300.0);
        assert_eq!(created_cook_time(&comps(0.3), &[], cookable.as_ref()), 300.0, "no itemModOrder: the components' order");
    }
}
