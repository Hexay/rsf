//! Truth `trains.<size>.<seed>.json` (tools/truth TrainDump): the scene's TrainTrackSplines (transform chain,
//! shared WorldSplineData LUTs, connections) and the TrainCar prefabs' bogie offsets. Floats are
//! hex bits; a LUT is base64 f32 LE `[distance, x, y, z]` in AddEntry order.

use base64::Engine as _;
use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value;

use crate::math::unity::transform::Local;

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
    /// Vanilla's `dataIndex`, one for each `data`.
    pub data_index: usize,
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
    /// By prefab id.
    pub cars: std::collections::HashMap<u32, CarDef>,
    /// `HittableByTrains` by prefab id.
    pub hittable: std::collections::HashMap<u32, super::train_hits::Hittable>,
    /// `TrainWagonLootData`; none without traincars.json: a fresh wagon stays empty.
    pub wagon_loot: Option<super::wagon_loot::WagonLoot>,
    /// The `CompleteTrain`s running on them: no truth, but here because a new Resource shifts Bevy's ids.
    pub live: crate::vehicle::engine::train_sets::CompleteTrains,
}

pub(super) fn bits(v: &Value) -> f32 {
    v.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).map_or(f32::NAN, f32::from_bits)
}

pub(super) fn floats(v: Option<&Value>) -> Vec<f32> {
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

pub(super) fn data(d: &Value) -> SplineData {
    let raw = d.get("lut").and_then(Value::as_str).and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok()).unwrap_or_default();
    let f: Vec<f32> = raw.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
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
        data_index: u("dataIndex"),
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

impl TrainTracks {
    pub fn from_json(j: &Value, prefab_id: impl Fn(&str) -> Option<u32>) -> Self {
        let arr = |k: &str| j.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        let cars = arr("cars").iter().filter_map(|c| {
            let id = prefab_id(c.get("prefab")?.as_str()?)?;
            Some((id, CarDef { front_bogie: vec(c.get("frontBogieLocalOffset")), rear_bogie: vec(c.get("rearBogieLocalOffset")) }))
        }).collect();
        TrainTracks {
            splines: arr("splines").iter().map(spline).collect(),
            datas: arr("datas").iter().map(data).collect(),
            cars,
            hittable: Default::default(),
            wagon_loot: None,
            live: Default::default(),
        }
    }
}

/// Startup: the loaded world's `<truth>/trains.<size>.<seed>.json` (`RSF_TRAINS_JSON` overrides: a
/// staged dump); none: no tracks (train cars keep their spawn pose).
pub fn load(world: &mut World) {
    let Some((size, seed)) = world.get_resource::<crate::world::WorldInfo>().map(|w| (w.size, w.seed)) else { return };
    let truth = world.resource::<crate::config::ServerConfig>().truth.join(format!("trains.{size}.{seed}.json"));
    let path = std::env::var_os("RSF_TRAINS_JSON").map_or(truth, Into::into);
    let Ok(text) = std::fs::read_to_string(&path) else {
        tracing::debug!("train tracks: no {}", path.display());
        return;
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(j) => {
            let mut t = TrainTracks::from_json(&j, |p| world.resource::<super::Prefabs>().id_of(p));
            let cars = super::train_hits::json(&world.resource::<crate::config::ServerConfig>().truth);
            t.hittable = super::train_hits::hittables(&cars);
            t.wagon_loot = super::wagon_loot::WagonLoot::from_json(&cars);
            tracing::info!("train tracks: {} splines, {} cars", t.splines.len(), t.cars.len());
            world.insert_resource(t);
        }
        Err(e) => tracing::warn!("{}: {e}", path.display()),
    }
}
