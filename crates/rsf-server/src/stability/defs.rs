//! Per-prefab socket data: `PrefabAttribute.server.FindAll<Socket_Base>(prefabID)` and
//! `StabilityEntity.grounded`, from the truth dump (building.json `constructions[].sockets`,
//! entities.json `fields.grounded`). Socket order is the dump's (`Construction.allSockets`,
//! `GetComponentsInChildren` order), which is the attribute order `InitEntityLinks` iterates.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use bevy_ecs::prelude::Resource;
use rsf_physics::vanilla::Bounds;
use rsf_physics::{Quat, Vec3};
use serde::Deserialize;

use crate::Error;

/// The socket classes whose `CanConnect` differ; anything else is `Socket_Base.CanConnect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocketKind {
    Construction,
    /// `ConstructionSocket_Elevator`: also a physics clearance check (not ported).
    Elevator,
    Stability,
    Neighbour,
    Corner,
    Other,
}

/// One `Socket_Base` attribute of a prefab.
#[derive(Debug, Clone, PartialEq)]
pub struct SocketDef {
    pub name: String,
    /// `GetType().Name`: `IsCompatible` wants equal types.
    pub type_name: String,
    pub kind: SocketKind,
    pub male: bool,
    pub female: bool,
    pub female_no_stability: bool,
    pub monogamous: bool,
    /// `PrefabAttribute.worldPosition` / `worldRotation`: relative to the prefab root.
    pub position: Vec3,
    pub rotation: Quat,
    /// `new Bounds(selectCenter, selectSize)`.
    pub select: Bounds,
    /// `ConstructionSocket.socketType` / `blockType` ("" for other kinds).
    pub socket_type: String,
    pub block_type: String,
    /// `ConstructionSocket.support` / `StabilitySocket.support`; 0 for other kinds.
    pub support: f32,
}

/// What a socketed prefab brings to `InitEntityLinks` and `StabilityEntity`.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockDef {
    pub prefab_id: u32,
    /// Its entity is a `StabilityEntity` (entities.json `typeChain`).
    pub stability: bool,
    /// `StabilityEntity.grounded`: foundations.
    pub grounded: bool,
    pub sockets: Vec<SocketDef>,
}

/// Every socketed prefab by id.
#[derive(Resource, Debug, Clone, Default)]
pub struct BlockDefs(pub HashMap<u32, Arc<BlockDef>>);

#[derive(Deserialize)]
struct RawV3 {
    x: f32,
    y: f32,
    z: f32,
}

#[derive(Deserialize)]
struct RawQ {
    x: f32,
    y: f32,
    z: f32,
    w: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSocket {
    #[serde(rename = "$type")]
    type_name: String,
    #[serde(rename = "$worldPosition")]
    position: RawV3,
    #[serde(rename = "$worldRotation")]
    rotation: RawQ,
    socket_name: String,
    male: bool,
    female: bool,
    #[serde(default)]
    female_no_stability: bool,
    #[serde(default)]
    monogamous: bool,
    select_center: RawV3,
    select_size: RawV3,
    #[serde(default)]
    socket_type: Option<String>,
    #[serde(default)]
    block_type: Option<String>,
    #[serde(default)]
    support: Option<f32>,
}

#[derive(Deserialize)]
struct RawConstruction {
    #[serde(rename = "$prefabID")]
    prefab_id: u32,
    sockets: Vec<RawSocket>,
}

#[derive(Deserialize)]
struct RawBuilding {
    constructions: Vec<RawConstruction>,
}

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

fn v3(v: &RawV3) -> Vec3 {
    rsf_physics::v3(v.x, v.y, v.z)
}

fn kind(type_name: &str) -> SocketKind {
    match type_name {
        "ConstructionSocket" => SocketKind::Construction,
        "ConstructionSocket_Elevator" => SocketKind::Elevator,
        "StabilitySocket" => SocketKind::Stability,
        "NeighbourSocket" => SocketKind::Neighbour,
        "CornerSocket" => SocketKind::Corner,
        _ => SocketKind::Other,
    }
}

fn socket(s: RawSocket) -> SocketDef {
    let kind = kind(&s.type_name);
    SocketDef {
        name: s.socket_name,
        kind,
        male: s.male,
        female: s.female,
        female_no_stability: s.female_no_stability,
        monogamous: s.monogamous,
        position: v3(&s.position),
        rotation: rsf_physics::quat(s.rotation.x, s.rotation.y, s.rotation.z, s.rotation.w),
        select: Bounds::from_size(v3(&s.select_center), v3(&s.select_size)),
        socket_type: s.socket_type.unwrap_or_default(),
        block_type: s.block_type.unwrap_or_default(),
        support: match kind {
            SocketKind::Construction | SocketKind::Elevator | SocketKind::Stability => {
                s.support.unwrap_or(1.0)
            }
            _ => 0.0,
        },
        type_name: s.type_name,
    }
}

impl BlockDefs {
    /// `<dir>/building.json` + `<dir>/entities.json`.
    pub fn load(dir: &Path) -> Result<Self, Error> {
        let read = |name: &str| {
            let p = dir.join(name);
            std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))
        };
        Self::from_json(&read("building.json")?, &read("entities.json")?)
    }

    pub fn from_json(building: &str, entities: &str) -> Result<Self, Error> {
        let b: RawBuilding =
            serde_json::from_str(building).map_err(|e| format!("building.json: {e}"))?;
        let ents: Vec<RawEntity> =
            serde_json::from_str(entities).map_err(|e| format!("entities.json: {e}"))?;
        let ents: HashMap<u32, RawEntity> = ents.into_iter().map(|e| (e.prefab_id, e)).collect();
        let mut defs = HashMap::new();
        for c in b.constructions {
            if c.sockets.is_empty() {
                continue;
            }
            let e = ents.get(&c.prefab_id);
            let stability = e.is_some_and(|e| e.chain.iter().any(|t| t == "StabilityEntity"));
            defs.insert(
                c.prefab_id,
                Arc::new(BlockDef {
                    prefab_id: c.prefab_id,
                    stability,
                    grounded: stability && e.is_some_and(|e| e.fields.grounded),
                    sockets: c.sockets.into_iter().map(socket).collect(),
                }),
            );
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
