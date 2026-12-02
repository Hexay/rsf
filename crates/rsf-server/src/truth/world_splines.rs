//! worldsplines.json (tools/truth `PrefabSplineDump`): the `WorldSpline`s under entity prefabs,
//! merged into each prefab's `components.world_splines`.

use serde_json::Value;

use super::Prefabs;
use super::trains::{SplineData, bits, chain, data};
use crate::Error;
use crate::math::unity::transform::Local;

pub const FILE: &str = "worldsplines.json";

/// One `WorldSpline` in prefab space and its `GetData()`.
#[derive(Debug, Clone)]
pub struct PrefabSpline {
    /// Its transform path below the prefab root.
    pub path: String,
    /// Local poses, the root's first (skip it: the entity's own transform stands in).
    pub chain: Vec<Local>,
    /// `WorldSplineData.inputLUTInterval`
    pub lut_interval: f32,
    pub data: SplineData,
}

pub fn apply(json: &str, prefabs: &mut Prefabs) -> Result<(), Error> {
    let root: Value = serde_json::from_str(json).map_err(|e| format!("{FILE}: {e}"))?;
    let Some(map) = root.as_object() else { return Err(format!("{FILE}: not an object").into()) };
    for (path, list) in map {
        let Some(info) = prefabs.id_of(path).and_then(|id| prefabs.get_mut(id)) else { continue };
        info.components.world_splines = list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                Some(PrefabSpline {
                    path: s.get("path")?.as_str()?.to_owned(),
                    chain: chain(s.get("chain")),
                    lut_interval: bits(s.get("lutInterval")?),
                    data: data(s.get("data")?),
                })
            })
            .collect();
    }
    Ok(())
}
