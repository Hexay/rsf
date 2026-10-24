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
    (cookable.is_some() || burnable.is_some()).then_some(BaseItemDef {
        cookable,
        burnable,
    })
}
