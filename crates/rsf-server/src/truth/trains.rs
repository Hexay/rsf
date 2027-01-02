//! Truth `trains.<size>.<seed>.json` (tools/truth TrainDump): the scene's TrainTrackSplines (transform chain,
//! shared WorldSplineData LUTs, connections) and the TrainCar prefabs' bogie offsets. Floats are
//! hex bits; a LUT is base64 f32 LE `[distance, x, y, z]` in AddEntry order.

use base64::Engine as _;
use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value;

use crate::math::unity::transform::Local;
use crate::vehicle::engine::tracks_of_map;
use crate::world::layers::TerrainLayers;

/// `WorldSplineData`: `LUTValues[i]` holds the points with `FloorToInt(distance) == i`.
#[derive(Debug, Clone, Default)]
pub struct SplineData {
    pub length: f32,
    pub start: Vec3,
    pub end: Vec3,
    pub start_tangent: Vec3,
    pub end_tangent: Vec3,
    pub lut: Vec<Vec<(f32, Vec3)>>,
}

/// `ConnectedTrackInfo`: `reverse` is `TrackOrientation.Reverse`.
#[derive(Debug, Clone, Copy)]
pub struct Link {
    pub track: usize,
    pub reverse: bool,
}

#[derive(Debug, Clone)]
pub struct Spline {
    pub path: String,
    pub data: usize,
    /// Vanilla's `dataIndex`, one for each `data`; -1: a rail's own curve.
    pub data_index: i32,
    /// Local poses, root first.
    pub chain: Vec<Local>,
    pub rotation: Quat,
    pub local_scale: Vec3,
    pub next: Vec<Link>,
    pub prev: Vec<Link>,
    pub straightest_next: usize,
    pub straightest_prev: usize,
    pub is_station: bool,
    pub above_ground_spawn: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct CarDef {
    pub front_bogie: Vec3,
    pub rear_bogie: Vec3,
}

#[derive(Resource, Debug, Default)]
pub struct TrainTracks {
    pub splines: Vec<Spline>,
    pub datas: Vec<SplineData>,
    /// `SidingSplines`, in the order the map's rails come. A dump doesn't tell them; the dumped maps have none.
    pub sidings: Vec<usize>,
    /// By prefab id.
    pub cars: std::collections::HashMap<u32, CarDef>,
    /// `HittableByTrains` by prefab id.
    pub hittable: std::collections::HashMap<u32, super::train_hits::Hittable>,
    /// `TrainWagonLootData`; none without traincars.json: a fresh wagon stays empty.
    pub wagon_loot: Option<super::wagon_loot::WagonLoot>,
    /// The `CompleteTrain`s running on them: no truth, but here because a new Resource shifts Bevy's ids.
    pub live: crate::vehicle::engine::train_sets::CompleteTrains,
}

pub(crate) fn bits(v: &Value) -> f32 {
    v.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).map_or(f32::NAN, f32::from_bits)
}

pub(crate) fn floats(v: Option<&Value>) -> Vec<f32> {
    v.and_then(Value::as_array).map_or_else(Vec::new, |a| a.iter().map(bits).collect())
}

fn vec(v: Option<&Value>) -> Vec3 {
    let f = floats(v);
    if f.len() < 3 { Vec3::ZERO } else { v3(f[0], f[1], f[2]) }
}

fn links(v: Option<&Value>) -> Vec<Link> {
    let list = v.and_then(Value::as_array).into_iter().flatten();
    list.filter_map(|l| Some(Link { track: l.get(0)?.as_u64()? as usize, reverse: l.get(1)?.as_i64()? == 1 })).collect()
}

/// A dump's LUT is base64, trainprefabs.json's a list of hex bits.
pub(crate) fn data(d: &Value) -> SplineData {
    let f: Vec<f32> = match d.get("lut").and_then(Value::as_str) {
        Some(s) => {
            let raw = base64::engine::general_purpose::STANDARD.decode(s).unwrap_or_default();
            raw.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
        }
        None => floats(d.get("lut")),
    };
    let entries = d.get("lutEntries").and_then(Value::as_u64).unwrap_or(0) as usize;
    let mut lut = vec![Vec::new(); entries];
    for p in f.as_chunks::<4>().0 {
        let i = crate::math::mathf::floor_to_int(p[0]).max(0) as usize;
        if i >= lut.len() {
            lut.resize(i + 1, Vec::new());
        }
        lut[i].push((p[0], v3(p[1], p[2], p[3])));
    }
    SplineData {
        length: d.get("length").map_or(0.0, bits),
        start: vec(d.get("start")),
        end: vec(d.get("end")),
        start_tangent: vec(d.get("startTangent")),
        end_tangent: vec(d.get("endTangent")),
        lut,
    }
}

/// tools/truth `TrainDump.Chain`: local poses, root first.
pub(super) fn chain(v: Option<&Value>) -> Vec<Local> {
    let nodes = v.and_then(Value::as_array).into_iter().flatten().map(|n| {
        let f = floats(Some(n));
        Local { position: v3(f[0], f[1], f[2]), rotation: quat(f[3], f[4], f[5], f[6]), scale: v3(f[7], f[8], f[9]) }
    });
    nodes.collect()
}

fn spline(s: &Value) -> Spline {
    let chain = chain(s.get("chain"));
    let r = floats(s.get("rotation"));
    let u = |k: &str| s.get(k).and_then(Value::as_u64).unwrap_or(0) as usize;
    Spline {
        path: s.get("path").and_then(Value::as_str).unwrap_or_default().to_owned(),
        data: u("data"),
        data_index: s.get("dataIndex").and_then(Value::as_i64).and_then(|i| i.try_into().ok()).unwrap_or(-1),
        chain,
        rotation: if r.len() == 4 { quat(r[0], r[1], r[2], r[3]) } else { Quat::IDENTITY },
        local_scale: vec(s.get("localScale")),
        next: links(s.get("next")),
        prev: links(s.get("prev")),
        straightest_next: u("straightestNext"),
        straightest_prev: u("straightestPrev"),
        is_station: s.get("isStation").and_then(Value::as_bool).unwrap_or(false),
        above_ground_spawn: s.get("aboveGroundSpawn").and_then(Value::as_bool).unwrap_or(false),
    }
}

/// The train cars of a dump or of trainprefabs.json, by prefab id.
pub(crate) fn cars(list: &[Value], prefab_id: impl Fn(&str) -> Option<u32>) -> std::collections::HashMap<u32, CarDef> {
    let car = |c: &Value| {
        let id = prefab_id(c.get("prefab")?.as_str()?)?;
        Some((id, CarDef { front_bogie: vec(c.get("frontBogieLocalOffset")), rear_bogie: vec(c.get("rearBogieLocalOffset")) }))
    };
    list.iter().filter_map(car).collect()
}

impl TrainTracks {
    pub fn from_json(j: &Value, prefab_id: impl Fn(&str) -> Option<u32>) -> Self {
        let arr = |k: &str| j.get(k).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        TrainTracks {
            splines: arr("splines").iter().map(spline).collect(),
            datas: arr("datas").iter().map(data).collect(),
            cars: cars(arr("cars"), prefab_id),
            ..Default::default()
        }
    }
}

/// The loaded world's tracks: its dump's (`RSF_TRAINS_JSON` overrides: a staged one), else worked out from the map.
fn tracks(world: &World, layers: Option<&TerrainLayers>) -> Result<Option<TrainTracks>, String> {
    let Some(map) = world.get_resource::<crate::world::WorldInfo>() else { return Ok(None) };
    let truth = &world.resource::<crate::config::ServerConfig>().truth;
    let prefab_id = |p: &str| world.resource::<super::Prefabs>().id_of(p);
    let dump = std::env::var_os("RSF_TRAINS_JSON").map_or_else(|| truth.join(format!("trains.{}.{}.json", map.size, map.seed)), Into::into);
    if let Ok(text) = std::fs::read_to_string(&dump) {
        let j = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", dump.display()))?;
        return Ok(Some(TrainTracks::from_json(&j, prefab_id)));
    }
    if !truth.join(tracks_of_map::PREFABS).exists() {
        tracing::debug!("train tracks: no {}", dump.display());
        return Ok(None);
    }
    let started = std::time::Instant::now();
    let t = tracks_of_map::build(truth, map, layers, world.resource::<super::StringPool>(), prefab_id)?;
    tracing::info!("train tracks worked out in {:.2} s", started.elapsed().as_secs_f64());
    Ok(Some(t))
}

/// Startup. A world without tracks leaves its train cars at their spawn pose.
pub fn load(world: &mut World, layers: Option<&TerrainLayers>) {
    let mut t = match tracks(world, layers) {
        Ok(Some(t)) => t,
        Ok(None) => return,
        Err(e) => return tracing::warn!("no train tracks: {e}"),
    };
    let cars = super::train_hits::json(&world.resource::<crate::config::ServerConfig>().truth);
    t.hittable = super::train_hits::hittables(&cars);
    t.wagon_loot = super::wagon_loot::WagonLoot::from_json(&cars);
    tracing::info!("train tracks: {} splines, {} cars", t.splines.len(), t.cars.len());
    world.insert_resource(t);
}
