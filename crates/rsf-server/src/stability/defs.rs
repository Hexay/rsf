//! Per-prefab socket data: `PrefabAttribute.server.FindAll<Socket_Base>(prefabID)` and
//! `StabilityEntity.grounded`. Sockets are `building::source`'s (the one building.json parse,
//! `Construction.allSockets` in `GetComponentsInChildren` order — the order `InitEntityLinks`
//! iterates); stability and `grounded` come from entities.json (`typeChain`, `fields.grounded`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use bevy_ecs::prelude::Resource;
use serde::Deserialize;

use crate::Error;
use crate::building::socket_def::Socket;
use crate::building::source::BuildingSource;

/// What a socketed prefab brings to `InitEntityLinks` and `StabilityEntity`.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockDef {
    pub prefab_id: u32,
    /// Its entity is a `StabilityEntity` (entities.json `typeChain`).
    pub stability: bool,
    /// `StabilityEntity.grounded`: foundations.
    pub grounded: bool,
    /// Shared with the prefab's `Construction.sockets`.
    pub sockets: Arc<Vec<Socket>>,
}

/// Every socketed prefab and every `StabilityEntity` (a static door has no socket) by id.
#[derive(Resource, Debug, Clone, Default)]
pub struct BlockDefs(pub HashMap<u32, Arc<BlockDef>>);

#[derive(Deserialize)]
struct RawEntity {
    #[serde(rename = "prefabID")]
    prefab_id: u32,
    #[serde(rename = "typeChain", default)]
    chain: Vec<String>,
    #[serde(default)]
    fields: RawFields,
}

#[derive(Deserialize, Default)]
struct RawFields {
    #[serde(default)]
    grounded: bool,
}

impl BlockDefs {
    /// `<dir>/building.json` + `<dir>/entities.json`.
    pub fn load(dir: &Path) -> Result<Self, Error> {
        Self::from_source(
            &BuildingSource::read(dir, None)?,
            &Self::read_entities(dir)?,
        )
    }

    pub fn read_entities(dir: &Path) -> Result<String, Error> {
        let p = dir.join("entities.json");
        std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()).into())
    }

    pub fn from_json(building: &str, entities: &str) -> Result<Self, Error> {
        Self::from_source(&BuildingSource::parse(building, None)?, entities)
    }

    pub fn from_source(src: &BuildingSource, entities: &str) -> Result<Self, Error> {
        let ents: Vec<RawEntity> =
            serde_json::from_str(entities).map_err(|e| format!("entities.json: {e}"))?;
        let ents: HashMap<u32, RawEntity> = ents.into_iter().map(|e| (e.prefab_id, e)).collect();
        let mut defs = HashMap::new();
        let mut add = |prefab_id: u32, sockets: Arc<Vec<Socket>>| {
            let e = ents.get(&prefab_id);
            let stability = e.is_some_and(|e| e.chain.iter().any(|t| t == "StabilityEntity"));
            if stability || !sockets.is_empty() {
                let grounded = stability && e.is_some_and(|e| e.fields.grounded);
                defs.insert(prefab_id, Arc::new(BlockDef { prefab_id, stability, grounded, sockets }));
            }
        };
        for &id in ents.keys().filter(|id| !src.sockets.contains_key(id)) {
            add(id, Arc::default());
        }
        for (&id, sockets) in &src.sockets {
            add(id, sockets.clone());
        }
        Ok(Self(defs))
    }

    pub fn get(&self, prefab_id: u32) -> Option<&Arc<BlockDef>> {
        self.0.get(&prefab_id)
    }

    pub fn insert(&mut self, def: BlockDef) {
        self.0.insert(def.prefab_id, Arc::new(def));
    }
}
