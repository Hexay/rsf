//! The cargo ship's data for a map nobody dumped: the ship itself (truth `cargoship.json`), the harbors' paths and the
//! FerryAvoid spheres of each map prefab (`cargoprefabs.json`) at the map's records, the patrol path (`patrol`).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rsf_physics::Vec3;
use rsf_unity::unity::transform::{Local, transform_point, world_position};
use serde::Deserialize;
use serde_json::Value;

use super::data::{Avoid, CargoData, Harbor};
use super::{harbor, patrol};
use crate::entity::map_prefabs::root_pose;
use crate::events::heli::data::{bits, vec};
use crate::physics::Physics;
use crate::spawn_group::map_scene::{self, chain, list, scale_of, text, yes};
use crate::truth::StringPool;
use crate::world::WorldInfo;

pub const PREFABS: &str = "cargoprefabs.json";
const SHIP: &str = "cargoship.json";

#[derive(Deserialize)]
struct Carried {
    harbors: HashMap<String, Vec<Value>>,
    #[serde(rename = "ferryAvoid")]
    ferry_avoid: HashMap<String, Vec<Value>>,
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The map prefabs whose monument is an oil rig.
///
/// port: MonumentInfo.IsOilRig
#[crate::probe::hit]
fn oil_rigs(scene: &Value) -> HashSet<&str> {
    let named = |v: &Value| list(v, "monuments").any(|m| text(m, "displayEnglish").to_lowercase().contains("oil rig"));
    scene["prefabs"].as_object().into_iter().flatten().filter(|(_, v)| named(v)).map(|(path, _)| path.as_str()).collect()
}

fn nodes(h: &Value, root: Local) -> Option<Vec<(Vec3, f32)>> {
    list(h, "nodes").map(|n| Some((world_position(&chain(root, n, "chain")?), bits(n.get("maxVelocityOnApproach")?)?))).collect()
}

fn avoided(c: &Value, root: Local) -> Option<Avoid> {
    let links = chain(root, c, "chain")?;
    let s = scale_of(&links);
    let largest = s.x.abs().max(s.y.abs()).max(s.z.abs());
    Some(Avoid { center: transform_point(&links, vec(c.get("center")?)?), radius: bits(c.get("radius")?)? * largest })
}

/// `physics`: the map alone, before its entities, as WorldSetup makes the path.
pub fn build(truth: &Path, map: &WorldInfo, physics: &Physics, pool: &StringPool) -> Result<CargoData, String> {
    let carried: Carried = read(&truth.join(PREFABS))?;
    let scene: Value = read(&truth.join(map_scene::FILE))?;
    let mut data = CargoData::load(&truth.join(SHIP))?;
    let names: Vec<String> = map.prefabs.iter().map(|p| pool.name(p.id).to_ascii_lowercase()).collect();
    // CargoNotifiers register in the records' order
    for (p, name) in map.prefabs.iter().zip(&names) {
        let root = root_pose(p);
        for h in carried.harbors.get(name).into_iter().flatten() {
            data.harbors.push(Harbor { approach_node: 0, nodes: nodes(h, root).ok_or_else(|| format!("{PREFABS}: {name}: a bad harbor path"))? });
        }
        for c in carried.ferry_avoid.get(name).into_iter().flatten().filter(|c| yes(c, "enabled") && yes(c, "isTrigger")) {
            data.avoid.push(avoided(c, root).ok_or_else(|| format!("{PREFABS}: {name}: a bad FerryAvoid sphere"))?);
        }
    }
    let rigs = oil_rigs(&scene);
    data.patrol = patrol::around(&physics.world, map.size as f32, |i| rigs.contains(names[i as usize].as_str())).unwrap_or_else(|| {
        tracing::warn!("Failed to generate ocean patrol path");
        Vec::new()
    });
    for (h, node) in harbor::approach_nodes(physics, &data.patrol, &data.harbors).into_iter().enumerate() {
        data.harbors[h].approach_node = node;
    }
    Ok(data)
}
