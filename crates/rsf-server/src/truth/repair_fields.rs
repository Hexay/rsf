//! `BaseCombatEntity.repair` (entities.json `fields.repair`).

use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Repair {
    pub enabled: bool,
    /// `itemTarget` (shortname): `BuildCost`'s blueprint.
    pub item: Option<String>,
    /// `ignoreForRepair` (shortname): left out of `RepairCost`.
    pub ignore: Option<String>,
    /// `repairEffect` / `repairFullEffect` / `repairFailedEffect` paths; `None` = not valid (the
    /// build fx defaults).
    pub effect: Option<String>,
    pub full_effect: Option<String>,
    pub failed_effect: Option<String>,
    pub construct: Option<Construct>,
}

pub fn parse(v: &Value) -> Repair {
    let Some(r) = v.get("repair") else { return Repair::default() };
    let s = |k: &str| r.get(k).and_then(Value::as_str).map(str::to_owned);
    let item = |k: &str| s(k).map(|p| super::fields::ref_name(&p).to_owned());
    Repair {
        enabled: r.get("enabled").and_then(Value::as_bool).unwrap_or(false),
        item: item("itemTarget"),
        ignore: item("ignoreForRepair"),
        effect: s("repairEffect"),
        full_effect: s("repairFullEffect"),
        failed_effect: s("repairFailedEffect"),
        construct: construct(v),
    }
}

/// `ConstructableEntity`'s build-by-hammer fields (its DoRepair: `combat::repair_construct`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Construct {
    /// `ingredients`: (shortname, amount).
    pub ingredients: Vec<(String, f32)>,
    pub hits_to_complete: i32,
    pub entity_to_spawn: Option<String>,
    pub spawn_effect: Option<String>,
    /// `states.Length`: the build stages UpdateState switches between.
    pub states: usize,
    /// `onlyRunTriggerCheckOnLastHit` / `onlyBlockWhenStanding` (CanRepair).
    pub only_run_trigger_check_on_last_hit: bool,
    pub only_block_when_standing: bool,
}

fn construct(v: &Value) -> Option<Construct> {
    let hits = v.get("hitsToComplete")?.as_i64()? as i32;
    let s = |k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    let ingredients = v.get("ingredients").and_then(Value::as_array).into_iter().flatten().filter_map(|i| {
        let item = super::fields::ref_name(i.get("itemDef")?.as_str()?).to_owned();
        Some((item, i.get("amount")?.as_f64()? as f32))
    });
    let states = v.get("states").and_then(Value::as_array).map_or(0, Vec::len);
    let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    Some(Construct {
        ingredients: ingredients.collect(),
        hits_to_complete: hits,
        entity_to_spawn: s("entityToSpawn"),
        spawn_effect: s("spawnEffect"),
        states,
        only_run_trigger_check_on_last_hit: b("onlyRunTriggerCheckOnLastHit"),
        only_block_when_standing: b("onlyBlockWhenStanding"),
    })
}
