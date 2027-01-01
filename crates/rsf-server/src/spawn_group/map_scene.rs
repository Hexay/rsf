//! spawngroups.json worked out for any map: the groups, spawners, puzzle resets, boat spawners and wake zones each map
//! prefab carries (truth `mapscene.json`), placed by the loaded .map's records, as the JSON `data::parse` reads.
//! TODO(exact): resets inside entities that groups spawn (a dwelling's `DwellersReset`), an underwater lab's
//! `WakeTrigger` (GenerateDungeonBase.SetupAI makes it), the order of a reset's groups and objects (PhysX's overlap
//! order); after a load vanilla's generators carry their own prefab's reset, without the map prefab's settings.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::math::lossy::lossy_scale;
use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::unity::transform::{Local, store, transform_point, world_position, world_rotation};
use serde_json::{Map, Value, json};

use crate::entity::map_prefabs::{Link, placed, root_pose};
use crate::world::WorldInfo;
use crate::world::layers::TerrainLayers;

pub const FILE: &str = "mapscene.json";

/// GetSpawnGroups' and GetResetObjects' overlap: radius, layer mask.
const REACH: f32 = 1.0;
const LAYER: i64 = 18;

type Rec = Map<String, Value>;

/// A placed collider the resets' overlap can find, and what it stands for.
struct Found {
    centre: Vec3,
    radius: f32,
    place: String,
    handler: i64,
}

#[derive(Default)]
struct Scene {
    groups: Vec<Value>,
    individuals: Vec<Value>,
    puzzles: Vec<(Vec3, Rec)>,
    boats: Vec<Value>,
    wakes: Vec<Value>,
    near_groups: Vec<Found>,
    near_objects: Vec<Found>,
    handlers: i64,
}

pub(crate) fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

pub(crate) fn hexed(f: f32) -> Value {
    format!("{:08x}", f.to_bits()).into()
}

pub(crate) fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v.get(k).and_then(Value::as_array).into_iter().flatten()
}

pub(crate) fn yes(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

pub(crate) fn chain(root: Local, v: &Value, k: &str) -> Option<Vec<Local>> {
    let links: Vec<Link> = serde_json::from_value(v.get(k)?.clone()).ok()?;
    placed(root, &links)
}

pub(crate) fn point(p: Vec3) -> Value {
    json!({"x": p.x, "y": p.y, "z": p.z})
}

pub(crate) fn turn(q: Quat) -> Value {
    json!({"x": q.x, "y": q.y, "z": q.z, "w": q.w})
}

pub(crate) fn scale_of(chain: &[Local]) -> Vec3 {
    lossy_scale(chain.iter().map(|l| (l.rotation, l.scale)), world_rotation(chain))
}

/// `c` once the entity `below` levels above its end has left the scene (`SpawnAsMapEntity`: parent null).
pub(crate) fn detached(c: &[Local], below: usize) -> Vec<Local> {
    let (up, down) = c.split_at(c.len().saturating_sub(below));
    let own = Local { position: world_position(up), rotation: store(world_rotation(up)), scale: scale_of(up) };
    std::iter::once(own).chain(down.iter().copied()).collect()
}

/// The record with its world pose, `root` and path, as SpawnGroupDump.Pose.
fn posed(v: &Value, c: &[Local], root: &str, below: &str) -> Rec {
    let mut r = v.as_object().cloned().unwrap_or_default();
    for k in ["chain", "originChain", "colliders", "above", "destroyers", "order", "active"] {
        r.remove(k);
    }
    r.insert("$active".into(), true.into());
    r.insert("$root".into(), root.into());
    if below.is_empty() {
        // CreatePrefab names a prefab's root by its path
        r.insert("$name".into(), root.into());
    }
    r.insert("$path".into(), if below.is_empty() { root.into() } else { format!("{root}/{below}").into() });
    r.insert("$position".into(), point(world_position(c)));
    r.insert("$rotation".into(), turn(world_rotation(c)));
    r
}

/// `SphereCollider` in the world: PhysX takes the largest axis of the scale.
pub(crate) fn spheres(v: &Value, c: &[Local]) -> Vec<(Vec3, f32)> {
    let s = scale_of(c);
    let largest = s.x.abs().max(s.y.abs()).max(s.z.abs());
    let bits = |x: &Value| x.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).map(f32::from_bits);
    let on = list(v, "colliders").filter(|k| yes(k, "enabled") && k["layer"].as_i64() == Some(LAYER) && text(k, "type") == "SphereCollider");
    on.filter_map(|k| {
        let at = v3(bits(&k["center"][0])?, bits(&k["center"][1])?, bits(&k["center"][2])?);
        Some((transform_point(c, at), bits(&k["radius"])? * largest))
    })
    .collect()
}

/// SpawnGroup.Awake: the tiers it is for against the topology under it.
fn on_tier(layers: &TerrainLayers, v: &Value, at: Vec3) -> bool {
    const ALL: i32 = 0x1C00_0000;
    let tier = text(v, "Tier");
    let bit = |t: i32, name: &str| tier.split(", ").any(|x| x == name) || tier.parse::<i32>().is_ok_and(|n| n & t != 0);
    let mask = [(1, "Tier0", 0x0400_0000), (2, "Tier1", 0x0800_0000), (4, "Tier2", 0x1000_0000)].iter().filter(|(t, n, _)| bit(*t, n)).fold(0, |m, t| m | t.2);
    mask == ALL || mask & layers.topology.topology(layers.normalize(at.x), layers.normalize(at.z)) != 0
}

impl Scene {
    fn handler(&mut self, listed: bool) -> i64 {
        if !listed {
            return -1;
        }
        self.handlers += 1;
        self.handlers - 1
    }

    fn group(&mut self, layers: &TerrainLayers, v: &Value, root: Local, name: &str) -> Option<()> {
        let c = chain(root, v, "chain")?;
        let at = world_position(&c);
        let mut r = posed(v, &c, name, text(v, "$path"));
        let place = super::data::place(&Value::Object(r.clone()));
        let awake = on_tier(layers, v, at);
        let handler = self.handler(awake && !yes(v, "temporary"));
        for (centre, radius) in spheres(v, &c) {
            self.near_groups.push(Found { centre, radius, place: place.clone(), handler });
        }
        if awake {
            let points = list(v, "$points").filter(|p| yes(p, "active"));
            let points = points.filter_map(|p| Some(Value::Object(posed(p, &chain(root, p, "chain")?, name, text(p, "$path")))));
            r.insert("$points".into(), points.collect());
            r.insert("$handlerIndex".into(), handler.into());
            r.insert("$registered".into(), true.into());
            self.groups.push(Value::Object(r));
        }
        Some(())
    }

    fn individual(&mut self, v: &Value, root: Local, name: &str) -> Option<()> {
        let mut r = posed(v, &chain(root, v, "chain")?, name, text(v, "$path"));
        r.insert("$handlerIndex".into(), self.handler(true).into());
        self.individuals.push(Value::Object(r));
        Some(())
    }

    fn puzzle(&mut self, v: &Value, root: Local, name: &str) -> Option<()> {
        let whole = chain(root, v, "chain")?;
        let mut origin = chain(root, v, "originChain");
        let (c, name, below) = match v.get("entityName").and_then(Value::as_str) {
            Some(entity) => {
                let below = text(v, "entityPath");
                let deep = below.split('/').filter(|s| !s.is_empty()).count();
                // an origin inside the entity goes with it
                let own = whole.len() - deep;
                origin = origin.map(|o| if o.starts_with(&whole[..own]) { detached(&o, o.len() - own) } else { o });
                (detached(&whole, deep), entity, below)
            }
            None => (whole, name, text(v, "$path")),
        };
        let mut r = posed(v, &c, name, below);
        let origin = origin.map_or(Value::Null, |o| point(world_position(&o)));
        r.insert("$origin".into(), origin);
        let resets = list(v, "resetPositions").map(|p| {
            let at = super::data::vec(&json!({ "p": p }), "p");
            point(transform_point(&c, v3(at.x, at.y, at.z)))
        });
        r.insert("$resetWorld".into(), resets.collect());
        self.puzzles.push((world_position(&c), r));
        Some(())
    }

    fn reset_object(&mut self, v: &Value, root: Local, name: &str) -> Option<()> {
        let c = chain(root, v, "chain")?;
        let up = chain(root, v, "parentChain")?;
        let parent = match (v.get("entityName").and_then(Value::as_str), text(v, "entityPath")) {
            (Some(entity), below) if !below.is_empty() => posed(v, &up, entity, below.rsplit_once('/').map_or("", |(p, _)| p)),
            _ => posed(v, &up, name, text(v, "parentPath")),
        };
        let place = super::data::place(&Value::Object(parent));
        self.near_objects.extend(spheres(v, &c).into_iter().map(|(centre, radius)| Found { centre, radius, place: place.clone(), handler: -1 }));
        Some(())
    }

    /// One placed map prefab, its scripts in Awake's order.
    fn prefab(&mut self, layers: &TerrainLayers, v: &Value, root: Local, name: &str) {
        let mut waking: Vec<(&Value, bool)> = list(v, "groups").map(|g| (g, true)).chain(list(v, "individuals").map(|i| (i, false))).collect();
        waking.retain(|(r, _)| yes(r, "active") && r.get("entity").is_none());
        waking.sort_by_key(|(r, _)| r["order"].as_i64());
        for (r, group) in waking {
            let _ = if group { self.group(layers, r, root, name) } else { self.individual(r, root, name) };
        }
        for r in list(v, "puzzles").filter(|r| yes(r, "active")) {
            let _ = self.puzzle(r, root, name);
        }
        for r in list(v, "resetObjects").filter(|r| yes(r, "active")) {
            let _ = self.reset_object(r, root, name);
        }
        for (key, out) in [("boats", &mut self.boats), ("wakes", &mut self.wakes)] {
            for r in list(v, key).filter(|r| yes(r, "active")) {
                let Some(c) = chain(root, r, "chain") else { continue };
                let mut rec = posed(r, &c, name, text(r, "$path"));
                if key == "boats" {
                    let place = super::data::place(&Value::Object(rec.clone()));
                    rec.insert("$place".into(), place.into());
                }
                out.push(Value::Object(rec));
            }
        }
    }

    fn linked(self) -> Rec {
        let near = |from: &[Found], at: Vec3| -> Vec<(String, i64)> {
            let touch = |f: &&Found| {
                let (d, r) = (f.centre - at, f.radius + REACH);
                d.x * d.x + d.y * d.y + d.z * d.z <= r * r
            };
            from.iter().filter(touch).map(|f| (f.place.clone(), f.handler)).collect()
        };
        let puzzles = self.puzzles.into_iter().map(|(at, mut r)| {
            let groups = near(&self.near_groups, at);
            r.insert("$spawnGroups".into(), groups.iter().map(|g| Value::from(g.0.clone())).collect());
            r.insert("$spawnGroupHandlers".into(), groups.iter().map(|g| Value::from(g.1)).collect());
            r.insert("$resetObjects".into(), near(&self.near_objects, at).into_iter().map(|g| Value::from(g.0)).collect());
            Value::Object(r)
        });
        let mut out = Rec::new();
        out.insert("puzzles".into(), puzzles.collect());
        out.insert("groups".into(), self.groups.into());
        out.insert("individuals".into(), self.individuals.into());
        out.insert("boats".into(), self.boats.into());
        out.insert("wakes".into(), self.wakes.into());
        out
    }
}

/// The dungeon prefabs of a dump of any world, without that world's dungeons' cells.
fn dungeon_prefabs(truth: &std::path::Path) -> Value {
    let any = std::fs::read_to_string(truth.join("spawngroups.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let mut dungeons = any.and_then(|v| v.get("dungeons").cloned()).unwrap_or_else(|| json!([]));
    for d in dungeons.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
        d.remove("cells");
    }
    dungeons
}

/// This map's spawngroups.json; `None` without the per-prefab data or a map.
pub fn build(world: &World, layers: &TerrainLayers) -> Option<Value> {
    let map = world.get_resource::<WorldInfo>()?;
    let truth = &world.resource::<crate::config::ServerConfig>().truth;
    let path = truth.join(FILE);
    let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
    let mut file = read.map_err(|e| tracing::warn!("the map's spawn groups can't be worked out: {}: {e}", path.display())).ok()?;
    let mut prefabs: HashMap<String, Value> = serde_json::from_value(file.get_mut("prefabs")?.take()).ok()?;
    let paths = super::spawner_paths::SpawnerPaths::read(truth);
    prefabs.iter_mut().for_each(|(name, v)| paths.note(name, v));
    let pool = world.resource::<crate::truth::StringPool>();
    let mut scene = Scene::default();
    for (record, p) in map.prefabs.iter().enumerate() {
        let name = pool.name(p.id);
        let Some(v) = prefabs.get(&name.to_ascii_lowercase()) else { continue };
        let before = scene.groups.len();
        scene.prefab(layers, v, root_pose(p), name);
        scene.groups[before..].iter_mut().for_each(|g| g["$record"] = record.into());
    }
    let mut out = scene.linked();
    out.insert("seed".into(), map.seed.into());
    out.insert("size".into(), map.size.into());
    out.insert("prefabs".into(), file["dwellings"].take());
    out.insert("npcs".into(), file["npcs"].take());
    out.insert("dungeons".into(), dungeon_prefabs(truth));
    Some(Value::Object(out))
}
