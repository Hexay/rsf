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
    }
}
