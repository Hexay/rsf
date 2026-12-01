//! `prefabcomps.json` (truth `prefabcomps`, tools/truth PrefabCompDump): per entity prefab,
//! `BaseEntity.Components` and the `IOnParentSpawning` targets `BroadcastOnParentSpawning` walks,
//! both in `GetComponentsInChildren(includeInactive: true)` order. Prefab-nested only: children
//! parented at runtime are not in it.

use std::collections::HashMap;

use serde_json::Value;

use crate::Error;

pub const FILE: &str = "prefabcomps.json";

/// One component on the prefab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comp {
    /// Runtime type name (`HittableByTrains`, the root's entity type, …).
    pub type_name: String,
    /// Transform path from the prefab root ("" = the root).
    pub path: String,
    /// Every node below the root is `activeSelf` (an instance's root is active after CreatePrefab).
    pub active: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrefabComps {
    pub entity_components: Vec<Comp>,
    on_parent_spawning: Vec<Comp>,
}

impl PrefabComps {
    /// `GetComponentsInChildren<IOnParentSpawning>()` (active only) on a fresh instance.
    pub fn on_parent_spawning(&self) -> impl Iterator<Item = &Comp> {
        self.on_parent_spawning.iter().filter(|c| c.active)
    }

    /// Including the inactive ones, for checks against the dump.
    pub fn on_parent_spawning_all(&self) -> &[Comp] {
        &self.on_parent_spawning
    }
}

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default)]
pub struct PrefabCompTable(pub HashMap<u32, PrefabComps>);

impl PrefabCompTable {
    pub fn get(&self, prefab_id: u32) -> Option<&PrefabComps> {
        self.0.get(&prefab_id)
    }

    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("{FILE}: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let mut out = HashMap::new();
        for p in v["prefabs"].as_array().ok_or_else(|| bad("no prefabs"))? {
            let id = p["prefabID"].as_u64().ok_or_else(|| bad("prefab without prefabID"))? as u32;
            let comps = |k: &str| -> Result<Vec<Comp>, Error> {
                p[k].as_array()
                    .ok_or_else(|| bad(&format!("{id}: no {k}")))?
                    .iter()
                    .map(|c| {
                        Ok(Comp {
                            type_name: c["type"].as_str().ok_or_else(|| bad("component without type"))?.to_owned(),
                            path: c["path"].as_str().unwrap_or_default().to_owned(),
                            active: c["active"].as_bool().unwrap_or(true),
                        })
                    })
                    .collect()
            };
            out.insert(id, PrefabComps { entity_components: comps("entityComponents")?, on_parent_spawning: comps("onParentSpawning")? });
        }
        Ok(PrefabCompTable(out))
    }
}
