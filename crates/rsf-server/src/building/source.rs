//! building.json parsed once, with its sockets (every `Socket_Base` field, root and local poses)
//! carrying placebake's `SocketMod`s when a placement.json is given. Both `BuildingDefs`
//! (`super::load`) and W3's `BlockDefs` (`crate::stability::defs`) are built from this one parse
//! and share each prefab's socket list.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use serde_json::Value as Json;

use super::json::{quat_of, vec3_of};
use super::load_bake::{baked_mods, socket};
use super::socket_def::Socket;
use crate::Error;

#[derive(Debug, Clone, Default)]
pub struct BuildingSource {
    /// building.json (`constructions`, `grades`).
    pub truth: Json,
    /// placement.json, when building is enabled.
    pub bake: Option<Json>,
    /// `Construction.allSockets` per prefab id, in building.json order.
    pub sockets: HashMap<u32, Arc<Vec<Socket>>>,
}

fn read(p: &Path) -> Result<String, Error> {
    std::fs::read_to_string(p).map_err(|e| {
        format!(
            "{}: {e} (building.json: `task truth`; placement.json: `task building:bake`)",
            p.display()
        )
        .into()
    })
}

/// A truth-dump socket record (fields flat, poses as `$worldPosition` … `$localRotation`).
fn truth_socket(j: &Json) -> Option<Socket> {
    socket(
        j["$type"].as_str()?,
        j,
        (vec3_of(j, "$worldPosition"), quat_of(j, "$worldRotation")),
        (vec3_of(j, "$localPosition"), quat_of(j, "$localRotation")),
    )
}

impl BuildingSource {
    pub fn read(truth_dir: &Path, placement: Option<&Path>) -> Result<Self, Error> {
        let bake = placement.map(read).transpose()?;
        Self::parse(&read(&truth_dir.join("building.json"))?, bake.as_deref())
    }

    pub fn parse(truth: &str, bake: Option<&str>) -> Result<Self, Error> {
        let truth: Json = serde_json::from_str(truth).map_err(|e| format!("building.json: {e}"))?;
        let bake: Option<Json> = bake
            .map(serde_json::from_str)
            .transpose()
            .map_err(|e| format!("placement.json: {e}"))?;
        let mut mods: HashMap<u64, HashMap<String, Vec<_>>> = HashMap::new();
        for p in bake
            .as_ref()
            .and_then(|b| b["prefabs"].as_array())
            .into_iter()
            .flatten()
        {
            let Some(id) = p["prefabID"].as_u64() else {
                continue;
            };
            let per = mods.entry(id).or_default();
            for s in p["sockets"].as_array().into_iter().flatten() {
                let (name, m) = baked_mods(s);
                per.entry(name).or_insert(m);
            }
        }
        let mut sockets = HashMap::new();
        for c in truth["constructions"].as_array().into_iter().flatten() {
            let id = c["$prefabID"].as_u64().unwrap_or(0);
            let mut list: Vec<Socket> = c["sockets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(truth_socket)
                .collect();
            if let Some(per) = mods.get_mut(&id) {
                for s in &mut list {
                    s.mods = per.remove(&s.name).unwrap_or_default();
                }
            }
            sockets.insert(id as u32, Arc::new(list));
        }
        Ok(Self {
            truth,
            bake,
            sockets,
        })
    }

    /// The prefab's sockets (empty when it has none).
    pub fn sockets_of(&self, prefab: u32) -> Arc<Vec<Socket>> {
        self.sockets.get(&prefab).cloned().unwrap_or_default()
    }
}
