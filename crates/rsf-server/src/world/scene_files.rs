//! The small per-world files worked out for any map: the radiation, monuments, safe zones, spawn points and power
//! access points each map prefab carries (truth `mapscene.json`), placed by the loaded .map's records, as the JSON
//! those files hold. A world's own file goes first ([`read`]).

use bevy_ecs::prelude::*;
use rsf_physics::library::{position_seed, seed_value};
use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::unity::transform::{Local, local, transform_point, world_position, world_rotation};
use serde_json::{Map, Value, json};

use super::WorldInfo;
use crate::entity::map_prefabs::root_pose;
use crate::spawn_group::map_scene::{FILE, chain, detached, hexed, list, point, scale_of, spheres, text, turn, yes};
use crate::truth::per_world;
use crate::truth::world_bounds::{bits, vec};

type Rec = Map<String, Value>;

/// This world's `<stem>.<size>.<seed>.json`, else what its map gives; `None` without either.
pub fn read(world: &World, stem: &str) -> Option<Value> {
    match per_world::require(world, stem) {
        Some(path) => {
            let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()));
            read.map_err(|e| tracing::warn!("{}: {e}", path.display())).ok()
        }
        None => derived(world, stem),
    }
}

/// The file's JSON from the map's prefabs.
pub fn derived(world: &World, stem: &str) -> Option<Value> {
    let map = world.get_resource::<WorldInfo>()?;
    let truth = &world.resource::<crate::config::ServerConfig>().truth;
    let file = |name: &str| serde_json::from_str::<Value>(&std::fs::read_to_string(truth.join(name)).ok()?).ok();
    let key = match stem {
        "powerlinespawns" => "powerlines",
        "radiation" | "monuments" | "safezones" | "spawnpoints" => stem,
        _ => return None,
    };
    let scene = file(FILE)?;
    let prefabs = scene["prefabs"].as_object()?;
    let pool = world.get_resource::<crate::truth::StringPool>()?;
    let mut out = Vec::new();
    for (i, p) in (0u32..).zip(&map.prefabs) {
        let name = pool.name(p.id);
        let Some(v) = prefabs.get(&name.to_ascii_lowercase()) else { continue };
        let mut rows: Vec<&Value> = list(v, key).filter(|r| yes(r, "active")).collect();
        rows.sort_by_key(|r| r["order"].as_i64());
        out.extend(rows.into_iter().filter_map(|r| place(world, stem, r, (i, root_pose(p)), name)));
    }
    Some(match stem {
        "radiation" => json!({ "scene": out, "prefabs": file("radiation.json").map_or(Value::Null, |mut f| f["prefabs"].take()) }),
        "monuments" => json!({ "monuments": out }),
        "safezones" => json!({ "safeZones": out }),
        "spawnpoints" => json!({ "boot": by_type(out) }),
        _ => json!({ "seed": map.seed, "size": map.size, "spawns": standing(out) }),
    })
}

fn hex(v: Vec3) -> Value {
    [v.x, v.y, v.z].map(hexed).to_vec().into()
}

fn place(world: &World, stem: &str, v: &Value, (i, root): (u32, Local), name: &str) -> Option<Value> {
    let whole = chain(root, v, "chain")?;
    let (c, name, below) = match v.get("entityName").and_then(Value::as_str) {
        Some(entity) => {
            let below = text(v, "entityPath");
            (detached(&whole, below.split('/').filter(|s| !s.is_empty()).count()), entity, below)
        }
        None => (whole, name, text(v, "$path")),
    };
    let mut r = v.as_object().cloned().unwrap_or_default();
    for k in ["chain", "colliders", "above", "destroyers", "order", "active"] {
        r.remove(k);
    }
    r.insert("$active".into(), true.into());
    r.insert("$root".into(), name.into());
    r.insert("$path".into(), if below.is_empty() { name.into() } else { format!("{name}/{below}").into() });
    match stem {
        "radiation" => radiation(&mut r, v, &c),
        "monuments" => monument(&mut r, v, &c),
        "safezones" => safe_zone(&mut r, v, &c)?,
        "spawnpoints" => spawn_point(&mut r, &c),
        _ => access_point(world, &mut r, v, (i, root), &c),
    }
    Some(r.into())
}

fn radiation(r: &mut Rec, v: &Value, c: &[Local]) {
    let own = c.last().map_or(Vec3::ONE, |l| l.scale);
    let xyz = |k: &Value, f: &str| point(vec(&k[f]).unwrap_or(Vec3::ZERO));
    let below: Vec<Local> = std::iter::once(local(Vec3::ZERO, Quat::IDENTITY)).chain(c.iter().skip(1).copied()).collect();
    r.insert("$rootLocalPosition".into(), point(world_position(&below)));
    r.insert("$rootLocalRotation".into(), turn(world_rotation(&below)));
    r.insert("$rootScale".into(), point(scale_of(&c[..1])));
    let colliders = list(v, "colliders").map(|k| {
        let radius = bits(&k["radius"]);
        let mut out = json!({ "$type": k["type"], "center": xyz(k, "center"), "enabled": k["enabled"], "isTrigger": k["trigger"] });
        match radius {
            Some(radius) => out["radius"] = radius.into(),
            None => out["size"] = xyz(k, "size"),
        }
        out
    });
    r.insert("$colliders".into(), colliders.collect());
    r.insert("$fullPath".into(), r["$path"].clone());
    r.insert("$position".into(), point(world_position(c)));
    r.insert("$rotation".into(), turn(world_rotation(c)));
    r.insert("$rootPosition".into(), point(world_position(&c[..1])));
    r.insert("$localScale".into(), point(own));
    r.insert("$lossyScale".into(), point(scale_of(c)));
}

fn monument(r: &mut Rec, v: &Value, c: &[Local]) {
    let at = world_position(c);
    r.insert("position".into(), point(at));
    r.insert("positionBits".into(), hex(at));
    r.insert("rotation".into(), turn(world_rotation(c)));
    for k in ["boundsCenter", "boundsSize"] {
        r.insert(k.into(), point(vec(&v[k]).unwrap_or(Vec3::ZERO)));
    }
    r.insert("allowPatrolHeliCrash".into(), v["AllowPatrolHeliCrash"].clone());
    r.insert("isSafeZone".into(), v["IsSafeZone"].clone());
}

fn safe_zone(r: &mut Rec, v: &Value, c: &[Local]) -> Option<()> {
    let k = list(v, "colliders").next()?;
    let own = vec(&k["center"])?;
    let q = world_rotation(c);
    r.insert("collider".into(), k["type"].clone());
    // Collider.bounds.center: half the sum of the bounds' corners
    let reach = spheres(v, c).first().map_or(0.0, |s| s.1);
    let mid = |x: f32| ((x - reach) + (x + reach)) * 0.5;
    let at = transform_point(c, own);
    r.insert("center".into(), hex(v3(mid(at.x), mid(at.y), mid(at.z))));
    r.insert("position".into(), hex(world_position(c)));
    r.insert("rotation".into(), [q.x, q.y, q.z, q.w].map(hexed).to_vec().into());
    r.insert("lossyScale".into(), hex(scale_of(c)));
    match bits(&k["radius"]) {
        Some(radius) => {
            // ColliderEx.GetRadius(transform.localScale): its own scale, not the lossy one
            let s = c.last().map_or(Vec3::ONE, |l| l.scale);
            r.insert("radius".into(), hexed(radius * s.x.max(s.y).max(s.z)));
            r.insert("sphereRadius".into(), k["radius"].clone());
        }
        // TODO(exact): no map prefab has a box; a box's `radius` in the file is not read for one
        None => {
            r.insert("radius".into(), hexed(0.0));
            r.insert("boxCenter".into(), k["center"].clone());
            r.insert("boxSize".into(), k["size"].clone());
        }
    }
    for k in ["maxDepth", "maxAltitude"] {
        r.insert(k.into(), hexed(v[k].as_f64()? as f32));
    }
    Some(())
}

fn spawn_point(r: &mut Rec, c: &[Local]) {
    let q = world_rotation(c);
    r.insert("position".into(), hex(world_position(c)));
    r.insert("rotation".into(), [q.x, q.y, q.z, q.w].map(hexed).to_vec().into());
}

/// `gone`: a RandomDestroy or DestroyIfInMonumentNoBuildZone on it or above takes it at its Start, which sees the monuments
/// of earlier placements only (rsf-physics `world::build::blocked_by_monument`).
fn access_point(world: &World, r: &mut Rec, v: &Value, (i, root): (u32, Local), c: &[Local]) {
    let (p, q) = (world_position(c), world_rotation(c));
    let in_monument = |at: Vec3| {
        let near = rsf_physics::Volume::Sphere { center: at, radius: 0.1 };
        let phys = world.get_resource::<crate::physics::Physics>();
        phys.is_some_and(|p| p.world.prevent_building(&near).iter().any(|t| !t.monument.is_empty() && t.placement < i))
    };
    let seed = world.resource::<WorldInfo>().seed;
    let gone = list(v, "destroyers").filter(|d| yes(d, "enabled")).any(|d| {
        let Some(at) = chain(root, d, "chain").map(|c| world_position(&c)) else { return false };
        match (d["seed"].as_u64().and_then(|s| u32::try_from(s).ok()), bits(&d["probability"])) {
            (Some(own), Some(probability)) => seed_value(&mut position_seed(at, seed.wrapping_add(own))) <= probability,
            _ => in_monument(at),
        }
    });
    r.insert("position".into(), json!([p.x, p.y, p.z]));
    r.insert("rotation".into(), json!([q.x, q.y, q.z, q.w]));
    r.insert("gone".into(), gone.into());
}

/// `PowergridManager.powerlineAccessPointSpawns` once the destroyed ones have left it: `ListHashSet.Remove` puts the last in the hole.
fn standing(all: Vec<Value>) -> Vec<Value> {
    let mut on: Vec<usize> = (0..all.len()).collect();
    for i in (0..all.len()).filter(|&i| yes(&all[i], "gone")) {
        if let Some(k) = on.iter().position(|&x| x == i) {
            on.swap_remove(k);
        }
    }
    on.into_iter().map(|i| all[i].clone()).collect()
}

/// `BaseSpawnPoint.spawnPoints`: `Normal` never registers.
fn by_type(all: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for p in all.into_iter().filter(|p| text(p, "spawnPointType") != "Normal") {
        let ty = p["spawnPointType"].clone();
        let i = out.iter().position(|l| l["type"] == ty).unwrap_or_else(|| {
            out.push(json!({ "type": ty, "points": [] }));
            out.len() - 1
        });
        if let Some(points) = out[i]["points"].as_array_mut() {
            points.push(p);
        }
    }
    out
}
