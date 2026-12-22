//! `TerrainMeta.Path.Monuments`: each `MonumentInfo`'s OBB. Data = `<rsf.truth>/monuments.json`
//! (truth `monuments` dumper, run on a world that has them): per monument prefab its
//! MonumentInfo's root-space pose and `Bounds`, placed here by the map's prefab records.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use crate::math::unity::builtins::euler3 as euler;
use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{Quat, Vec3 as PVec3, v3};
use serde_json::Value;

use super::WorldInfo;
use crate::math::Vec3;
use crate::truth::StringPool;

#[derive(Resource, Debug, Default)]
pub struct Monuments {
    pub obbs: Vec<Obb>,
    /// The `shouldDisplayOnMap` ones' `obbBounds`, from the world's own
    /// `monuments.<size>.<seed>.json` (vanilla's transforms); empty without it.
    pub displayed: Vec<Obb>,
    /// `DestroyOutsideMonument.ourMonument` of its live carriers, an index into `obbs`; lookups only.
    pub ours: HashMap<Entity, usize>,
}

impl Monuments {
    #[crate::probe::hit]
    /// port: MonumentInfo.Distance(Vector3) — whether some monument's is under `dist`.
    pub fn any_within(&self, pos: Vec3, dist: f32) -> bool {
        self.obbs.iter().any(|o| o.distance(v3(pos.x, pos.y, pos.z)) < dist)
    }

    /// UpdateTimeCategory's `monument.shouldDisplayOnMap && monument.IsInBounds(position)` over
    /// `TerrainMeta.Path.Monuments`.
    pub fn displayed_in_bounds(&self, pos: Vec3) -> bool {
        self.displayed.iter().any(|o| crate::spawn_group::group_port::monument_is_in_bounds(o, v3(pos.x, pos.y, pos.z)))
    }
}

/// The per-world file's `shouldDisplayOnMap` records as `OBB(position, rotation, Bounds)`.
fn displayed(json: &Value) -> Vec<Obb> {
    let bits = |m: &Value| -> Option<PVec3> {
        let b: Vec<f32> = m.get("positionBits")?.as_array()?.iter().map(|h| Some(f32::from_bits(u32::from_str_radix(h.as_str()?, 16).ok()?))).collect::<Option<_>>()?;
        Some(v3(*b.first()?, *b.get(1)?, *b.get(2)?))
    };
    json.get("monuments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|m| m.get("shouldDisplayOnMap").and_then(Value::as_bool) == Some(true))
        .filter_map(|m| {
            let q = |k: &str| m.get("rotation").and_then(|o| o.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let bounds = Bounds { center: vec(m, "boundsCenter"), extents: vec(m, "boundsSize") * 0.5 };
            Some(Obb::new(bits(m)?, v3(1.0, 1.0, 1.0), Quat { x: q("x"), y: q("y"), z: q("z"), w: q("w") }, bounds))
        })
        .collect()
}

/// One MonumentInfo in its prefab's root space.
#[derive(Debug, Clone, Copy)]
struct Local {
    position: PVec3,
    rotation: Quat,
    bounds: Bounds,
}

fn vec(v: &Value, key: &str) -> PVec3 {
    let f = |k: &str| v.get(key).and_then(|o| o.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    v3(f("x"), f("y"), f("z"))
}

fn parse(json: &Value) -> HashMap<String, Vec<Local>> {
    let mut out: HashMap<String, Vec<Local>> = HashMap::new();
    for m in json.get("monuments").and_then(Value::as_array).into_iter().flatten() {
        let Some(root) = m.get("$root").and_then(Value::as_str) else { continue };
        let q = |k: &str| m.get("rootLocalRotation").and_then(|o| o.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        let l = Local {
            position: vec(m, "rootLocalPosition"),
            rotation: Quat { x: q("x"), y: q("y"), z: q("z"), w: q("w") },
            bounds: Bounds { center: vec(m, "boundsCenter"), extents: vec(m, "boundsSize") * 0.5 },
        };
        let list = out.entry(root.to_owned()).or_default();
        // every instance of a monument carries the same MonumentInfo
        if list.is_empty() {
            list.push(l);
        }
    }
    out
}

/// Reads `<rsf.truth>/monuments.json` (optional: without it no spawn is kept from monuments).
pub fn load(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("monuments.json");
    let json = match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("monuments: {}: {e} — none", path.display());
            return world.insert_resource(Monuments::default());
        }
    };
    let locals = parse(&json);
    let pool = world.resource::<StringPool>();
    let by_id: HashMap<u32, &Vec<Local>> = locals.iter().map(|(k, v)| (pool.get(k), v)).collect();
    let mut obbs = Vec::new();
    for p in &world.resource::<WorldInfo>().prefabs {
        let Some(list) = by_id.get(&p.id) else { continue };
        let (pos, s) = (v3(p.position.x, p.position.y, p.position.z), v3(p.scale.x, p.scale.y, p.scale.z));
        let rot = euler(p.rotation.x, p.rotation.y, p.rotation.z);
        for l in list.iter() {
            let at = pos + rot.rotate(s.mul_elem(l.position));
            obbs.push(Obb::new(at, v3(1.0, 1.0, 1.0), rot.mul_native(l.rotation), l.bounds));
        }
    }
    let info = world.resource::<WorldInfo>();
    let own = world.resource::<crate::config::ServerConfig>().truth.join(format!("monuments.{}.{}.json", info.size, info.seed));
    let displayed = std::fs::read_to_string(&own).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map_or_else(Vec::new, |j| displayed(&j));
    tracing::info!("monuments: {} placed, {} on the map ({})", obbs.len(), displayed.len(), own.display());
    world.insert_resource(Monuments { obbs, displayed, ..Default::default() });
}
