//! The world a fresh vanilla server has before any player builds: `ServerMgr`'s important
//! entities (EnvSync, the global network handler, the tree manager) and the SpawnHandler's
//! populations. No map, physics or navmesh.

use std::path::Path;

use rsf_plugins::spawns::{SpawnPopulation, populations_json};
use rsf_plugins::{EntityInfo, ItemInfo, Metabolism, NO_GROUP, Route, Site, SkyTime, Terrain, WorldView};
use serde_json::Value;

/// (net id, prefab id) of `net_global`, `net_env` and `tree_manager` (truth entities.json); net id 1
/// is the detached CommunityEntity (`rsf.community`).
const IMPORTANT: [(u64, u32); 3] = [(2, 3_337_594_668), (3, 3_134_327_264), (4, 1_308_421_945)];

const PLAYER_PREFAB: u32 = 4_108_440_852;
/// Net id of the first joined player (later ones follow).
const FIRST_PLAYER: u64 = 10;
/// The grid cell every joined player stands in and subscribes to.
const PLAYER_GROUP: u32 = 1;

/// `spawn_populations`: truth spawns.json's density populations, empty distributions (no map).
/// Joined players are spawned entities in one network group, as vanilla's are.
pub struct Fresh {
    pub populations: String,
    players: Vec<u64>,
}

impl Fresh {
    pub fn new(truth: &Path) -> Self {
        let text = std::fs::read_to_string(truth.join("spawns.json")).unwrap_or_default();
        let v: Value = serde_json::from_str(&text).unwrap_or_default();
        let all: Vec<SpawnPopulation> = ["populations", "convarPopulations"]
            .iter()
            .filter_map(|k| v.get(k)?.as_array())
            .flatten()
            .filter(|p| matches!(p["$type"].as_str(), Some("DensitySpawnPopulation" | "ConvarControlledSpawnPopulation")))
            .map(population)
            .collect();
        Self { populations: populations_json(&all), players: Vec::new() }
    }

    fn player_info(&self, i: usize) -> EntityInfo {
        let net_id = FIRST_PLAYER + i as u64;
        EntityInfo { net_id, prefab_id: PLAYER_PREFAB, user_id: self.players[i], group: PLAYER_GROUP, ..Default::default() }
    }
}

fn population(p: &Value) -> SpawnPopulation {
    let s = |k: &str| p[k].as_str().unwrap_or_default().to_owned();
    let f = |k: &str| p[k].as_f64().unwrap_or_default() as f32;
    let i = |k: &str| p[k].as_i64().unwrap_or_default() as i32;
    let b = |k: &str| p[k].as_bool().unwrap_or_default();
    SpawnPopulation {
        name: s("$name"),
        type_name: s("$type"),
        convar: p["PopulationConvar"].as_str().map(str::to_owned),
        target_density: f("_targetDensity"),
        spawn_rate: f("SpawnRate"),
        cluster_size_min: i("ClusterSizeMin"),
        cluster_size_max: i("ClusterSizeMax"),
        scale_with_large_maps: b("ScaleWithLargeMaps"),
        scale_with_spawn_filter: b("ScaleWithSpawnFilter"),
        scale_with_server_population: b("ScaleWithServerPopulation"),
        enforce_population_limits: b("EnforcePopulationLimits"),
        align_to_normal: b("AlignToNormal"),
        ..Default::default()
    }
}

fn info(&(net_id, prefab_id): &(u64, u32)) -> EntityInfo {
    EntityInfo { net_id, prefab_id, group: NO_GROUP, ..Default::default() }
}

impl WorldView for Fresh {
    fn spawn_populations(&mut self, out: &mut Vec<u8>) {
        out.extend(self.populations.as_bytes());
    }

    fn entities(&mut self, out: &mut Vec<EntityInfo>) {
        out.extend(IMPORTANT.iter().map(info));
    }

    fn entity(&mut self, net_id: u64) -> Option<EntityInfo> {
        if let Some(i) = net_id.checked_sub(FIRST_PLAYER).filter(|&i| i < self.players.len() as u64) {
            return Some(self.player_info(i as usize));
        }
        IMPORTANT.iter().find(|e| e.0 == net_id).map(info)
    }

    fn player(&mut self, user_id: u64) -> Option<EntityInfo> {
        if user_id == 0 {
            return None;
        }
        let i = self.players.iter().position(|&u| u == user_id).unwrap_or_else(|| {
            self.players.push(user_id);
            self.players.len() - 1
        });
        Some(self.player_info(i))
    }

    fn metabolism(&mut self, _user_id: u64) -> Option<Metabolism> {
        None
    }

    fn inventory(&mut self, _user_id: u64, _out: &mut Vec<ItemInfo>) {}

    fn sky(&mut self) -> Option<SkyTime> {
        None
    }

    fn team(&mut self, _key: u64, _by_user: bool, _out: &mut Vec<u64>) {}

    fn terrain(&mut self, _kind: Terrain, _x: f32, _z: f32) -> Option<f64> {
        None
    }

    fn subscribers(&mut self, group: u32, out: &mut Vec<u64>) {
        if group == PLAYER_GROUP {
            out.extend(&self.players);
        }
    }

    fn original(&mut self, _site: Site, _call: &Route) -> f64 {
        0.0
    }
}
