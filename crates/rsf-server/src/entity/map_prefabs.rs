//! The map's own entities worked out from the loaded .map: what each map prefab carries (truth `mapprefabs.json`),
//! placed by the map's records. The same list as a world's own `mapspawn.<size>.<seed>.json`, for any map. No map
//! prefab has a RandomDestroy or DestroyIfInMonumentNoBuildZone over an entity (the dump's `destroyers`), so none falls out.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::math::lossy::lossy_scale;
use rsf_physics::{Vec3, quat, v3};
use rsf_unity::unity::transform::{Local, local, store, transform_point, world_position, world_rotation};
use serde::Deserialize;

use super::init_flags::ACCESS_LEVELS;
use super::map_spawn::{Rec, Wire};
use crate::math::unity::builtins::euler3 as euler;
use crate::math::unity::mul;
use crate::world::WorldInfo;

pub const FILE: &str = "mapprefabs.json";

#[derive(Deserialize)]
struct File {
    prefabs: HashMap<String, Carried>,
}

#[derive(Deserialize)]
struct Carried {
    entities: Vec<Nested>,
    #[serde(default)]
    spawners: Vec<Spawner>,
}

/// Floats are bits; a chain link is position, rotation, scale, the prefab's root first.
pub(crate) type Link = [String; 10];

#[derive(Deserialize)]
struct Nested {
    active: bool,
    chain: Vec<Link>,
    prefab: String,
    #[serde(rename = "prefabID")]
    prefab_id: u32,
    name: String,
    kept: bool,
    flags: i32,
    /// An entity above it in the prefab: `SpawnAsMapEntity` passes it by.
    parent: Option<i32>,
    #[serde(rename = "accessLevel")]
    access_level: Option<usize>,
    #[serde(default, rename = "ioOutputs")]
    io_outputs: Vec<NestedWire>,
    #[serde(rename = "ioSlots")]
    io_slots: Option<serde_json::Value>,
    #[serde(rename = "vendingOrders")]
    vending_orders: Option<String>,
    #[serde(rename = "translationToken")]
    translation_token: Option<String>,
}

/// `to`: the far end's index in the prefab's entities.
#[derive(Deserialize)]
struct NestedWire {
    slot: usize,
    to: i32,
    #[serde(rename = "toSlot")]
    to_slot: i32,
}

#[derive(Deserialize)]
struct Spawner {
    active: bool,
    chain: Vec<Link>,
    entities: Vec<ToSpawn>,
}

#[derive(Deserialize)]
struct ToSpawn {
    prefab: String,
    position: [String; 3],
    rotation: [String; 4],
}

fn floats<const N: usize>(s: &[String; N]) -> Option<[f32; N]> {
    let mut v = [0.0; N];
    for (v, s) in v.iter_mut().zip(s) {
        *v = f32::from_bits(u32::from_str_radix(s, 16).ok()?);
    }
    Some(v)
}

/// A map record's pose, as its prefab's root stands: Instantiate keeps the rotation it is given, unnormalized.
pub(crate) fn root_pose(p: &rsf_proto::generated::protobuf::PrefabData) -> Local {
    let mut root = local(v3(p.position.x, p.position.y, p.position.z), euler(p.rotation.x, p.rotation.y, p.rotation.z));
    root.scale = v3(p.scale.x, p.scale.y, p.scale.z);
    root
}

/// The chain with the map record's pose for the prefab's root.
pub(crate) fn placed(root: Local, chain: &[Link]) -> Option<Vec<Local>> {
    let below = chain.iter().skip(1).map(|l| {
        let v = floats(l)?;
        Some(Local { position: v3(v[0], v[1], v[2]), rotation: quat(v[3], v[4], v[5], v[6]), scale: v3(v[7], v[8], v[9]) })
    });
    std::iter::once(Some(root)).chain(below).collect()
}

/// `PrefabName@x,y,z` in position bits: tools/tap SpawnOrder's order.
fn key(prefab: &str, p: Vec3) -> String {
    format!("{prefab}@{:08x},{:08x},{:08x}", p.x.to_bits(), p.y.to_bits(), p.z.to_bits())
}

/// Vector3's `!=`.
fn scaled(s: Vec3) -> Option<[f32; 3]> {
    let d = s - Vec3::ONE;
    (d.x * d.x + d.y * d.y + d.z * d.z >= 9.999_999_4e-11).then_some([s.x, s.y, s.z])
}

impl Nested {
    fn rec(&self, root: Local, all: &[Nested]) -> Option<Rec> {
        // TODO(exact): root motion drifts elevator, vent and bunker hatch doors up to 0.6 mm by then (tests/map_prefabs.rs)
        let chain = placed(root, &self.chain)?;
        let (p, r) = (world_position(&chain), world_rotation(&chain));
        let wire = |w: &NestedWire| {
            let to = all.get(usize::try_from(w.to).ok()?)?;
            Some(Wire { slot: w.slot, to: key(&to.prefab, world_position(&placed(root, &to.chain)?)), to_slot: w.to_slot })
        };
        let access = self.access_level.and_then(|l| ACCESS_LEVELS.get(l.checked_sub(1)?)).copied().unwrap_or(0);
        Some(Rec {
            key: key(&self.prefab, p),
            prefab_id: self.prefab_id,
            pos: [p.x, p.y, p.z],
            rot: [r.x, r.y, r.z, r.w],
            scale: scaled(lossy_scale(chain.iter().map(|l| (l.rotation, l.scale)), r)),
            kept: self.kept,
            skip: self.parent.map(|_| "parent".into()),
            io_outputs: self.io_outputs.iter().filter_map(wire).collect(),
            flags: self.flags | access,
            // CreatePrefab names a prefab's root by its path
            go_path: (chain.len() > 1).then(|| format!("/{}", self.name)),
            vending_orders: self.vending_orders.clone(),
            translation_token: self.translation_token.clone(),
            io_slots: self.io_slots.clone(),
        })
    }
}

impl ToSpawn {
    /// FindMapEntities' `CreateEntity` at a SceneToPrefabSpawner.
    fn rec(&self, chain: &[Local], pool: &crate::truth::StringPool) -> Option<Rec> {
        let ([x, y, z], [i, j, k, w]) = (floats(&self.position)?, floats(&self.rotation)?);
        let p = transform_point(chain, v3(x, y, z));
        let r = store(mul(world_rotation(chain), quat(i, j, k, w)));
        Some(Rec { key: key(&self.prefab, p), prefab_id: pool.get(&self.prefab), pos: [p.x, p.y, p.z], rot: [r.x, r.y, r.z, r.w], ..Rec::default() })
    }
}

/// What `SaveRestore.FindMapEntities` finds in the loaded scene, in `key` order, equal keys in the map's record
/// order; `None` without the per-prefab data or a map.
pub fn find(world: &World) -> Option<Vec<Rec>> {
    let map = world.get_resource::<WorldInfo>()?;
    let path = world.resource::<crate::config::ServerConfig>().truth.join(FILE);
    let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<File>(&t).map_err(|e| e.to_string()));
    let file = read.map_err(|e| tracing::warn!("the map's entities can't be worked out: {}: {e}", path.display())).ok()?;
    let pool = world.resource::<crate::truth::StringPool>();
    let mut out = Vec::new();
    for p in &map.prefabs {
        let Some(carried) = file.prefabs.get(&pool.name(p.id).to_ascii_lowercase()) else { continue };
        let root = root_pose(p);
        out.extend(carried.entities.iter().filter(|n| n.active).filter_map(|n| n.rec(root, &carried.entities)));
        for s in carried.spawners.iter().filter(|s| s.active) {
            let Some(chain) = placed(root, &s.chain) else { continue };
            out.extend(s.entities.iter().filter_map(|e| e.rec(&chain, pool)));
        }
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    Some(out)
}
