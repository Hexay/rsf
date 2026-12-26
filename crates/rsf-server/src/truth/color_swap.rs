//! `colorswap.json` (tools/truth ColorSwapDump): `EntityColorSwapLookup`'s colour datasets and the
//! entity prefabs mapped to them, in serialized order.

use std::collections::HashMap;

use serde_json::Value;

use crate::Error;

pub const FILE: &str = "colorswap.json";

/// One `ColorDataset`; `entries` = its `colorDataEntries` names (english).
#[derive(Debug, Clone, PartialEq)]
pub struct ColorDataset {
    pub identifier: String,
    pub client_convar: String,
    pub entries: Vec<String>,
}

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default, PartialEq)]
pub struct ColorSwapLookup {
    pub datasets: Vec<ColorDataset>,
    by_prefab: HashMap<u32, usize>,
}

impl ColorSwapLookup {
    /// port: EntityColorSwapLookup.TryGetEntityColorDataset — keyed by prefabID; rows whose
    /// ref/entity/dataset didn't resolve are absent, as in `entityColorDataLookup`.
    #[crate::probe::hit]
    pub fn dataset_of(&self, prefab_id: u32) -> Option<&ColorDataset> {
        self.by_prefab.get(&prefab_id).map(|&i| &self.datasets[i])
    }

    /// port: EntityColorSwapLookup.TryGetColorDataset — the first dataset with `identifier`
    /// (vanilla's TryAdd keeps the first of a duplicate).
    #[crate::probe::hit]
    pub fn dataset(&self, identifier: &str) -> Option<&ColorDataset> {
        self.datasets.iter().find(|d| d.identifier == identifier)
    }

    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("colorswap: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let mut out = ColorSwapLookup::default();
        if v["present"].as_bool() != Some(true) {
            return Ok(out);
        }
        let s = |x: &Value| x.as_str().unwrap_or_default().to_owned();
        for d in v["datasets"].as_array().ok_or_else(|| bad("no datasets"))? {
            out.datasets.push(ColorDataset {
                identifier: s(&d["identifier"]),
                client_convar: s(&d["clientConVar"]),
                entries: d["entries"].as_array().map(|a| a.iter().map(|e| s(&e["nameEnglish"])).collect()).unwrap_or_default(),
            });
        }
        for e in v["entities"].as_array().ok_or_else(|| bad("no entities"))? {
            let (Some(id), Some(set)) = (e["prefabID"].as_u64(), e["dataset"].as_str()) else { continue };
            let Some(i) = out.datasets.iter().position(|d| d.identifier == set) else { continue };
            // a repeated prefabID throws in Dictionary.Add after the field is assigned: later rows never land
            if out.by_prefab.contains_key(&(id as u32)) {
                break;
            }
            out.by_prefab.insert(id as u32, i);
        }
        Ok(out)
    }
}
