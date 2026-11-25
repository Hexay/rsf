//! `livestockspecies.json` (truth `livestockspecies`): each `LivestockSpecies` a livestock prefab names,
//! keyed by the asset ref its `Species` field carries (`livestock_specials::species_handle`).

use std::collections::HashMap;

use rsf_ai::livestock::Species;
use serde_json::Value;

pub const FILE: &str = "livestockspecies.json";

/// A `LivestockSpecies`' prefab refs (`resourcePath`; None = an invalid `GameObjectRef`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpeciesForms {
    pub adult_female: Option<String>,
    pub adult_male: Option<String>,
}

impl SpeciesForms {
    /// port: Rust.Ai.Gen2.LivestockSpecies.AdultFor
    #[crate::probe::hit]
    pub fn adult_for(&self, male: bool) -> Option<&str> {
        if !male { self.adult_female.as_deref() } else { self.adult_male.as_deref() }
    }
}

pub fn from_json(text: &str) -> Result<HashMap<Species, SpeciesForms>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
    let obj = v.as_object().ok_or(format!("{FILE}: not an object"))?;
    let path = |s: &Value, k: &str| s.get(k).and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_owned);
    Ok(obj
        .iter()
        .map(|(asset, s)| (super::livestock_specials::species_handle(asset), SpeciesForms { adult_female: path(s, "AdultFemale"), adult_male: path(s, "AdultMale") }))
        .collect())
}
