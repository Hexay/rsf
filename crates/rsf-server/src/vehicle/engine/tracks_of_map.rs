//! The train tracks of a map nobody dumped: each map prefab's (truth `trainprefabs.json`) at the map's records and the
//! map's rails, joined as `track_join`.

use std::collections::HashMap;
use std::path::Path;

use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::unity::transform::{Local, local, world_position, world_rotation};
use serde::Deserialize;
use serde_json::Value;

use super::track_curve::{spline_data, tangents};
use super::track_join::{Track, link, split};
use crate::entity::map_prefabs::root_pose;
use crate::spawn_group::map_scene::{chain, list, text, yes};
use crate::truth::StringPool;
use crate::truth::trains::{self, Spline, SplineData, TrainTracks, bits, floats};
use crate::world::WorldInfo;
use crate::world::layers::TerrainLayers;

pub const PREFABS: &str = "trainprefabs.json";

#[derive(Deserialize)]
struct Carried {
    curves: Vec<Value>,
    tracks: HashMap<String, Vec<Value>>,
    cars: Vec<Value>,
}

/// A track alone at its place; `path` without the place.
fn placed(path: &str, chain: Vec<Local>, points: Vec<Vec3>, tangents: Vec<Vec3>) -> Track {
    let at = world_position(&chain);
    let spline = Spline {
        path: format!("{path}@{:08x},{:08x},{:08x}", at.x.to_bits(), at.y.to_bits(), at.z.to_bits()),
        data: 0,
        data_index: -1,
        rotation: world_rotation(&chain),
        local_scale: chain.last().map_or(Vec3::ONE, |l| l.scale),
        chain,
        next: Vec::new(),
        prev: Vec::new(),
        straightest_next: 0,
        straightest_prev: 0,
        is_station: false,
        above_ground_spawn: false,
    };
    Track { spline, hierarchy: 0, siding: None, lut_interval: 0.25, points, tangents, next: Vec::new(), prev: Vec::new() }
}

fn vectors(v: &Value, k: &str) -> Vec<Vec3> {
    list(v, k).map(|p| floats(Some(p))).filter_map(|f| Some(v3(*f.first()?, *f.get(1)?, *f.get(2)?))).collect()
}

fn int(v: &Value, k: &str) -> Option<i32> {
    v.get(k)?.as_i64()?.try_into().ok()
}

fn carried(v: &Value, root: Local, name: &str) -> Option<Track> {
    let (points, tangents) = (vectors(v, "points"), vectors(v, "tangents"));
    if points.len() < 2 || points.len() != tangents.len() {
        return None;
    }
    let below = text(v, "$path");
    let path = if below.is_empty() { name.to_owned() } else { format!("{name}/{below}") };
    let mut t = placed(&path, chain(root, v, "chain")?, points, tangents);
    t.spline.data_index = int(v, "dataIndex")?;
    t.spline.is_station = yes(v, "isStation");
    t.spline.above_ground_spawn = yes(v, "aboveGroundSpawn");
    t.hierarchy = int(v, "hierarchy")?;
    t.lut_interval = bits(v.get("lutInterval")?);
    Some(t)
}

/// Whether the biome leaves a track in the scene: a monument's crossings lie there with and without snow.
///
/// port: BiomeVisuals.OnEnable
#[crate::probe::hit]
fn shown(v: &Value, root: Local, layers: Option<&TerrainLayers>) -> Option<bool> {
    let choice = v.get("choice").filter(|c| !c.is_null());
    let Some(choice) = choice else { return Some(true) };
    let at = world_position(&chain(root, choice, "chain")?);
    let here = || layers.map_or(2, |l| l.biome.max_type(l.normalize(at.x), l.normalize(at.z), -1));
    let biome = int(choice, "fixed").unwrap_or_else(here);
    Some(if matches!(biome, 1 | 2 | 4 | 8) { int(choice, "biomes")? & biome != 0 } else { yes(choice, "default") })
}

/// port: GenerateRailMeshes.AddTrackSpline
#[crate::probe::hit]
fn rails(map: &WorldInfo) -> Vec<Track> {
    let mut sidings = 0..;
    let rail = |p: &rsf_proto::generated::protobuf::PathData| {
        let name = p.name.as_deref().filter(|n| n.contains("Rail") && p.nodes.len() >= 2)?;
        let nodes: Vec<Vec3> = p.nodes.iter().map(|n| v3(n.x, n.y, n.z)).collect();
        let raised = nodes.iter().map(|n| v3(n.x, n.y + 0.41, n.z)).collect();
        let mut t = placed(name, vec![local(Vec3::ZERO, Quat::IDENTITY)], raised, tangents(&nodes));
        t.hierarchy = p.hierarchy;
        t.spline.above_ground_spawn = p.hierarchy == 2;
        t.siding = if p.hierarchy == 2 { sidings.next() } else { None };
        Some(t)
    };
    map.paths.iter().filter_map(rail).collect()
}

/// The map's tracks joined, in TrainDump's order, with what the file carries beside them.
pub struct Joined {
    pub tracks: Vec<Track>,
    /// By `Spline::data`.
    pub curves: Vec<SplineData>,
    pub cars: Vec<Value>,
}

pub fn joined(truth: &Path, map: &WorldInfo, layers: Option<&TerrainLayers>, pool: &StringPool) -> Result<Joined, String> {
    let path = truth.join(PREFABS);
    let read = std::fs::read_to_string(&path).map_err(|e| e.to_string());
    let file: Carried = read.and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut tracks = Vec::new();
    for p in &map.prefabs {
        let name = pool.name(p.id);
        let root = root_pose(p);
        for v in file.tracks.get(&name.to_ascii_lowercase()).into_iter().flatten().filter(|v| yes(v, "active")) {
            let bad = || format!("{PREFABS}: {name}: a bad track");
            if shown(v, root, layers).ok_or_else(bad)? {
                tracks.push(carried(v, root, name).ok_or_else(bad)?);
            }
        }
    }
    tracks.extend(rails(map));
    split(&mut tracks);
    tracks.sort_by(|a, b| a.spline.path.cmp(&b.spline.path));
    link(&mut tracks);
    let mut curves: Vec<SplineData> = file.curves.iter().map(trains::data).collect();
    let shared = curves.len();
    for t in &mut tracks {
        t.spline.data = usize::try_from(t.spline.data_index).ok().filter(|i| *i < shared).unwrap_or_else(|| {
            curves.push(spline_data(&t.points, &t.tangents, t.lut_interval));
            curves.len() - 1
        });
    }
    Ok(Joined { tracks, curves, cars: file.cars })
}

pub fn build(truth: &Path, map: &WorldInfo, layers: Option<&TerrainLayers>, pool: &StringPool, prefab_id: impl Fn(&str) -> Option<u32>) -> Result<TrainTracks, String> {
    let Joined { tracks, curves: datas, cars } = joined(truth, map, layers, pool)?;
    let links = |l: &[super::track_join::Joint]| l.iter().map(|j| trains::Link { track: j.track, reverse: j.reverse }).collect();
    let mut sidings: Vec<(usize, usize)> = tracks.iter().enumerate().filter_map(|(i, t)| Some((t.siding?, i))).collect();
    sidings.sort_unstable();
    let splines = tracks.into_iter().map(|t| Spline { next: links(&t.next), prev: links(&t.prev), ..t.spline });
    Ok(TrainTracks { splines: splines.collect(), sidings: sidings.into_iter().map(|(_, i)| i).collect(), datas, cars:trains::cars(&cars, prefab_id), ..Default::default() })
}
