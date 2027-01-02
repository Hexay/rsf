//! The cargo ship's data: truth cargo.<size>.<seed>.json (tools/truth CargoDump): the prefab's pose chains
//! (crate spawns, water line), `TerrainMeta.Path.OceanPatrolFar`, the registered harbors with
//! their dumped approach node (`harbor::calculate_harbor_approach_nodes` recomputes it when the
//! physics scene is loaded) and the FerryAvoid trigger spheres. World-dependent: dumped on the world it runs, or `of_map`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};
use serde_json::Value;

use crate::events::heli::data::{bits, chain_of, vec};
use crate::math::unity::transform::Local;
use crate::npc::brain::spawner_nav;

/// One `CargoShip.harbors` entry: its `BasePath` nodes (position, `maxVelocityOnApproach`).
#[derive(Debug, Clone)]
pub struct Harbor {
    pub approach_node: usize,
    pub nodes: Vec<(PVec3, f32)>,
}

/// A FerryAvoid trigger sphere in world space.
#[derive(Debug, Clone, Copy)]
pub struct Avoid {
    pub center: PVec3,
    pub radius: f32,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct CargoData {
    pub patrol: Vec<PVec3>,
    pub harbors: Vec<Harbor>,
    /// `hasCalculatedApproaches`
    pub approaches_calculated: bool,
    pub avoid: Vec<Avoid>,
    /// `crateSpawns`' pose chains, list order.
    pub crate_spawns: Vec<Vec<Local>>,
    pub water_line: Vec<Local>,
    pub layouts: i32,
    pub locked_crate: String,
    pub elite_crate: String,
    pub military_crate: String,
    pub junk_crate: String,
    /// `spawnGroups` as dumped (`$layout`, `$points` with their `$chain`s), parsed when a layout
    /// activates (prefab ids need the string pool).
    pub spawn_groups: Vec<Value>,
    /// `astarGraphs`, which the groups' `$astar` index.
    pub graphs: Vec<std::sync::Arc<spawner_nav::Graph>>,
}

impl CargoData {
    pub fn from_json(j: &Value) -> Self {
        let arr = |k: &str| j.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        let ship = j.get("ship").cloned().unwrap_or(Value::Null);
        let path = |k: &str| ship.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let transforms = j.get("transforms").cloned().unwrap_or(Value::Null);
        let water_line = ship.get("waterLine").and_then(Value::as_str).and_then(|n| transforms.get(n)).map(chain_of).unwrap_or_default();
        Self {
            patrol: arr("oceanPatrolFar").iter().filter_map(vec).collect(),
            harbors: arr("harbors").iter().filter_map(harbor).collect(),
            approaches_calculated: false,
            avoid: arr("ferryAvoid").iter().filter_map(avoid).collect(),
            crate_spawns: arr("crateSpawns").iter().map(chain_of).collect(),
            water_line,
            layouts: j.get("layouts").and_then(Value::as_i64).unwrap_or(2) as i32,
            locked_crate: path("lockedCratePrefab"),
            elite_crate: path("eliteCratePrefab"),
            military_crate: path("militaryCratePrefab"),
            junk_crate: path("junkCratePrefab"),
            spawn_groups: arr("spawnGroups"),
            graphs: spawner_nav::graphs(&arr("astarGraphs")),
        }
    }

    /// Layout `layout`'s spawn groups, each point on its chain under the ship, in reverse dump
    /// order: vanilla's SpawnInitials run that way (its NPCs' net ids, out/events8/cargo1).
    pub fn layout_groups(&self, layout: u32, pool: &crate::truth::StringPool) -> Vec<crate::spawn_group::Group> {
        let of_layout = |g: &&Value| g.get("$layout").and_then(Value::as_u64) == Some(u64::from(layout));
        let groups = self.spawn_groups.iter().filter(of_layout).rev();
        groups
            .enumerate()
            .map(|(i, g)| {
                let mut out = crate::spawn_group::anchored::parse(g, pool);
                out.nav = spawner_nav::parse(g, i, &self.graphs);
                let points = g.get("$points").and_then(Value::as_array).into_iter().flatten();
                for (p, v) in out.points.iter_mut().zip(points) {
                    p.chain = v.get("$chain").map(chain_of).unwrap_or_default();
                }
                out
            })
            .collect()
    }

    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let j: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self::from_json(&j))
    }
}

fn harbor(h: &Value) -> Option<Harbor> {
    let nodes = h.get("nodes")?.as_array()?.iter().filter_map(|n| Some((vec(n.get("position")?)?, bits(n.get("maxVelocityOnApproach")?)?))).collect();
    Some(Harbor { approach_node: usize::try_from(h.get("approachNode")?.as_i64()?).ok()?, nodes })
}

/// An enabled trigger `SphereCollider` (the only FerryAvoid shape in 26139947's monuments).
fn avoid(c: &Value) -> Option<Avoid> {
    if c.get("type")?.as_str()? != "SphereCollider" || !c.get("isTrigger")?.as_bool()? || !c.get("enabled")?.as_bool()? {
        return None;
    }
    let (pos, local, s) = (vec(c.get("position")?)?, vec(c.get("center")?)?, vec(c.get("lossyScale")?)?);
    let rot = crate::events::heli::data::rot(c.get("rotation")?)?;
    let center = pos + rot.rotate(v3(local.x * s.x, local.y * s.y, local.z * s.z));
    let scale = s.x.abs().max(s.y.abs()).max(s.z.abs());
    Some(Avoid { center, radius: bits(c.get("radius")?)? * scale })
}

/// Startup: the loaded world's `<truth>/cargo.<size>.<seed>.json` (`truth::per_world::require`), else worked out
/// (`of_map`) over `physics`, which has the map's placements and no entity yet. Without either: no patrol path, the
/// ship stays put.
pub fn install(world: &mut World, physics: &crate::physics::Physics, pool: &crate::truth::StringPool) {
    let data = match crate::truth::per_world::require(world, "cargo") {
        Some(path) => CargoData::load(&path).unwrap_or_else(|e| panic!("cargo: {e} (tools/truth CargoDump on this world)")),
        None => worked_out(world, physics, pool),
    };
    world.insert_resource(data);
}

fn worked_out(world: &World, physics: &crate::physics::Physics, pool: &crate::truth::StringPool) -> CargoData {
    let truth = &world.resource::<crate::config::ServerConfig>().truth;
    let Some(map) = world.get_resource::<crate::world::WorldInfo>() else { return CargoData::default() };
    if physics.world.terrain().is_none() || !truth.join(super::of_map::PREFABS).exists() {
        return CargoData::default();
    }
    let started = std::time::Instant::now();
    match super::of_map::build(truth, map, physics, pool) {
        Ok(d) => {
            tracing::info!("cargo ship's path worked out in {:.1} s: {} points, {} harbors", started.elapsed().as_secs_f64(), d.patrol.len(), d.harbors.len());
            d
        }
        Err(e) => {
            tracing::warn!("the cargo ship stays put: {e}");
            CargoData::default()
        }
    }
}
