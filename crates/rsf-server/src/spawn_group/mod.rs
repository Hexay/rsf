//! Vanilla's scene `SpawnGroup`s under lockstep: each `forceInitialSpawn` group's
//! `Invoke(SpawnInitial, 1)` from Awake and every puzzle reset's `ResetTick` cadence join the
//! start list, and SpawnInitial spawns as vanilla does, drawing at vanilla's sites — the
//! spawned entities' ServerInit draws included ([`spawn`], [`npc`]). Data =
//! `<rsf.truth>/spawngroups.json` (truth `spawngroups`, built for one world: `seed`/`size`).
//! Not yet: SpawnHandler's group tick (`SpawnRepeating`, individual spawners), dungeon groups
//! (`ProceduralDynamicDungeon.InitSpawnGroups`), navmesh sampling, loadout items, AI brains.

mod data;
mod npc;
mod spawn;

use std::collections::HashMap;

use bevy_ecs::prelude::*;

pub use data::{Dwelling, Group};
use crate::entity::invoke_handler::{InvokeAction, Key};

/// One live group: its data (world space), which points are free, and what it spawned.
#[derive(Debug, Clone)]
pub struct Live {
    pub def: Group,
    pub free: Vec<bool>,
    pub spawned: Vec<(Entity, u32)>,
}

impl Live {
    fn new(def: Group) -> Self {
        Self { free: vec![true; def.points.len()], def, spawned: Vec::new() }
    }
}

#[derive(Resource, Debug, Default)]
pub struct SpawnGroups {
    pub live: Vec<Live>,
    pub dwellings: HashMap<u32, Dwelling>,
    pub npcs: HashMap<u32, (i32, bool)>,
}

/// The invoke sender of group `live[i]` (no networkable: net id 0).
#[derive(Component, Debug, Clone, Copy)]
pub struct GroupSender(pub usize);

/// A puzzle reset's sender: cadence only (its resets are 30 min out).
#[derive(Component, Debug, Clone, Copy)]
pub struct Ticker;

#[derive(Resource, Debug, Default)]
struct Tickers(Vec<data::Ticker>);

/// Reads spawngroups.json when it is for this world; none otherwise.
pub fn load(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("spawngroups.json");
    let json: serde_json::Value = match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => return tracing::warn!("spawn groups: {}: {e} — none", path.display()),
    };
    let d = data::parse(&json, world.resource::<crate::truth::StringPool>());
    let w = world.resource::<crate::world::WorldInfo>();
    if (d.seed, d.size) != (w.seed, w.size) {
        return tracing::warn!("spawn groups: data is for world {}/{}, this is {}/{} — none", d.seed, d.size, w.seed, w.size);
    }
    tracing::info!("spawn groups: {} scene groups, {} dwelling prefabs, {} puzzle resets", d.groups.len(), d.dwellings.len(), d.tickers.len());
    world.insert_resource(SpawnGroups { live: d.groups.into_iter().map(Live::new).collect(), dwellings: d.dwellings, npcs: d.npcs });
    world.insert_resource(Tickers(d.tickers));
}

/// The start list's scene invokes (`determinism::start`): `(type, method, place, action)`.
pub fn boot_invokes(world: &mut World) -> Vec<(String, &'static str, String, InvokeAction)> {
    let mut out = Vec::new();
    let groups: Vec<(usize, String, String)> = world.get_resource::<SpawnGroups>().map_or_else(Vec::new, |s| {
        let force = s.live.iter().enumerate().filter(|(_, l)| l.def.force_initial);
        force.map(|(i, l)| (i, l.def.type_name.clone(), l.def.place.clone())).collect()
    });
    for (i, type_name, place) in groups {
        let method = if type_name == "NPCSpawner" { "NPCSpawner.SpawnInitial" } else { "SpawnGroup.SpawnInitial" };
        let sender = world.spawn(GroupSender(i)).id();
        out.push((type_name, method, place, action(sender, method, 1.0, -1.0, 0.0)));
    }
    for t in world.remove_resource::<Tickers>().unwrap_or_default().0 {
        let sender = world.spawn(Ticker).id();
        out.push((t.type_name, "PuzzleReset.ResetTick", t.place, action(sender, "PuzzleReset.ResetTick", 0.0, t.repeat, t.random)));
    }
    out
}

pub(crate) fn action(sender: Entity, method: &'static str, initial: f32, repeat: f32, random: f32) -> InvokeAction {
    InvokeAction { key: Key { sender, method }, id: 0, initial, repeat, random }
}

/// Runs the invoke's action when it is a spawn group's or puzzle reset's.
pub fn run(world: &mut World, method: &str, sender: Entity) -> bool {
    match method {
        "SpawnGroup.SpawnInitial" | "NPCSpawner.SpawnInitial" => {
            if let Some(GroupSender(i)) = world.get::<GroupSender>(sender).copied() {
                spawn::spawn_initial(world, i);
            }
            true
        }
        "PuzzleReset.ResetTick" => true,
        _ => false,
    }
}
