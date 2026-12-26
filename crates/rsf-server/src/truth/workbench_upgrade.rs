//! `ItemModWorkbenchUpgrade` and its subclasses, as items.json carries them.

use serde_json::Value;

use super::item_mods::{Component, kind};

/// One upgrade item's mod: the base class's virtual getters with the subclass's fields.
#[derive(Debug, Clone, PartialEq)]
pub struct UpgradeDef {
    pub minimum_level: i32,
    pub install_effect: Option<String>,
    /// `GetTechTreeCostMultiplier` (`1 - costReduction`).
    pub tech_tree_cost: f32,
    pub range: f32,
    pub min_comfort: f32,
    /// `ItemModWorkbenchAccelerated`: `speedBonusPerItem`, `maxSpeedMultiplier`.
    pub accelerated: Option<(f32, f32)>,
    /// `ItemModWorkbenchReinforced`: the health bonus at levels 1 to 3, then the IO bench's.
    pub reinforced: Option<[f32; 4]>,
    /// `ItemModWorkbenchPrototype`: `costMultiplier`, `failChance`.
    pub prototype: Option<(f32, f32)>,
    /// `ItemModWorkbenchRecycleBin.maxRefundFraction`.
    pub refund: Option<f32>,
    pub efficiency: Option<Efficiency>,
    /// `ItemModWorkbenchDefensive.bonusSlots`.
    pub armor_slots: Option<i32>,
}

/// `ItemModWorkbenchEfficiency`.
#[derive(Debug, Clone, PartialEq)]
pub struct Efficiency {
    pub bonus_chance: f32,
    /// `ExcludedItems`, by shortname.
    pub excluded: Vec<String>,
}

fn efficiency(c: &Component, bonus_chance: f32) -> Efficiency {
    let excluded = c.get("ExcludedItems").and_then(Value::as_array).into_iter().flatten();
    Efficiency { bonus_chance, excluded: excluded.filter_map(Value::as_str).map(|n| super::fields::ref_name(n).to_owned()).collect() }
}

pub fn parse(components: &[Component]) -> Option<UpgradeDef> {
    let c = components.iter().find(|c| kind(c).starts_with("ItemModWorkbench"))?;
    let f = |k: &str| c.get(k).and_then(Value::as_f64).map(|v| v as f32);
    Some(UpgradeDef {
        minimum_level: f("minimumWorkbenchLevel").map_or(0, |v| v as i32),
        install_effect: c.get("installEffectPrefab").and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_owned),
        tech_tree_cost: 1.0 - f("costReduction").unwrap_or(0.0),
        range: f("rangeMultiplier").unwrap_or(1.0),
        min_comfort: f("comfortLevel").unwrap_or(0.0),
        accelerated: f("speedBonusPerItem").zip(f("maxSpeedMultiplier")),
        reinforced: (|| Some([f("healthBonusLevel1")?, f("healthBonusLevel2")?, f("healthBonusLevel3")?, f("healthBonusIOBench")?]))(),
        prototype: f("costMultiplier").zip(f("failChance")),
        refund: f("maxRefundFraction"),
        efficiency: f("bonusChance").map(|chance| efficiency(c, chance)),
        armor_slots: f("bonusSlots").map(|v| v as i32),
    })
}
