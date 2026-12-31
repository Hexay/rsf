//! An item's eat action from its items.json components: the `ItemModMenuOption` whose
//! `actionTarget` is its `ItemModConsume`, that mod's fields and its `ItemModConsumable`.

use serde_json::{Map, Value};

use super::fields::ref_name;

/// `ItemModConsumable.ConsumableEffect`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsumableEffect {
    /// `MetabolismAttribute.Type` name.
    pub kind: String,
    pub amount: f32,
    pub time: f32,
    pub only_if_health_less_than: f32,
}

/// `ItemAmountRandom`: an item and its `amount` curve (keys time, value, in, out tangent).
#[derive(Debug, Clone, PartialEq)]
pub struct Product {
    pub item: String,
    pub curve: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConsumeDef {
    /// The menu option's `commandName` that runs it.
    pub command: String,
    pub consume_effect: Option<String>,
    pub eat_gesture: String,
    pub product: Vec<Product>,
    pub block_when_cant_wield: bool,
    pub amount_to_consume: i32,
    pub condition_fraction_to_lose: f32,
    pub effects: Vec<ConsumableEffect>,
    /// `ItemModConsumable.modifiers` (teas).
    pub modifiers: Vec<super::modifier_defs::ModifierDef>,
}

fn f(v: &Value, k: &str) -> f32 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn of_type<'a>(comps: &'a [Map<String, Value>], t: &str) -> Option<&'a Map<String, Value>> {
    comps.iter().find(|c| c.get("$type").and_then(Value::as_str) == Some(t))
}

/// `None` without an `ItemModConsume` + `ItemModConsumable`. `command` is the menu option's
/// that targets it, "" for none (water: drunk only through a vessel's `consumecontents`). TODO
/// `primaryConsumable` (always null in 26139947's food).
pub fn parse(comps: &[Map<String, Value>]) -> Option<ConsumeDef> {
    let option = comps.iter().find(|c| {
        c.get("$type").and_then(Value::as_str) == Some("ItemModMenuOption")
            && c.get("actionTarget")
                .and_then(Value::as_str)
                .is_some_and(|t| t.split_once(':').is_some_and(|(ty, _)| ty == "ItemModConsume"))
    });
    let consume = Value::Object(of_type(comps, "ItemModConsume")?.clone());
    let consumable = Value::Object(of_type(comps, "ItemModConsumable")?.clone());
    let list = |v: &Value, k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    Some(ConsumeDef {
        command: option
            .and_then(|o| s(&Value::Object(o.clone()), "commandName"))
            .unwrap_or_default(),
        consume_effect: s(&consume, "consumeEffect"),
        eat_gesture: s(&consume, "eatGesture").unwrap_or_default(),
        product: list(&consume, "product")
            .iter()
            .filter_map(|p| {
                Some(Product {
                    item: ref_name(p.get("itemDef")?.as_str()?).to_owned(),
                    curve: p
                        .get("amount")?
                        .as_array()?
                        .iter()
                        .filter_map(|k| {
                            let k = k.as_array()?;
                            let n = |i: usize| k.get(i).and_then(Value::as_f64).map(|x| x as f32);
                            Some([n(0)?, n(1)?, n(2)?, n(3)?])
                        })
                        .collect(),
                })
            })
            .collect(),
        block_when_cant_wield: consume
            .get("blockConsumeWhenCantWieldItems")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        amount_to_consume: consumable
            .get("amountToConsume")
            .and_then(Value::as_i64)
            .unwrap_or(1) as i32,
        condition_fraction_to_lose: f(&consumable, "conditionFractionToLose"),
        effects: effects_of(&consumable),
        modifiers: super::modifier_defs::parse_defs(consumable.get("modifiers")),
    })
}

fn effects_of(consumable: &Value) -> Vec<ConsumableEffect> {
    let list = consumable.get("effects").and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .map(|e| ConsumableEffect {
            kind: s(e, "type").unwrap_or_default(),
            amount: f(e, "amount"),
            time: f(e, "time"),
            only_if_health_less_than: e
                .get("onlyIfHealthLessThan")
                .and_then(Value::as_f64)
                .map_or(1.0, |v| v as f32),
        })
        .collect()
}

/// The item's `ItemModConsumable.effects`, `None` without one (what `MedicalTool` applies).
pub fn consumable_effects(comps: &[Map<String, Value>]) -> Option<Vec<ConsumableEffect>> {
    of_type(comps, "ItemModConsumable").map(|c| effects_of(&Value::Object(c.clone())))
}

/// `ItemModConsumable.modifiers`.
pub fn consumable_modifiers(comps: &[Map<String, Value>]) -> Vec<super::modifier_defs::ModifierDef> {
    super::modifier_defs::parse_defs(of_type(comps, "ItemModConsumable").and_then(|c| c.get("modifiers")))
}

/// `ItemModConsumable.chickenCoopFood`.
pub fn chicken_coop_food(comps: &[Map<String, Value>]) -> bool {
    of_type(comps, "ItemModConsumable").and_then(|c| c.get("chickenCoopFood")?.as_bool()).unwrap_or(false)
}
