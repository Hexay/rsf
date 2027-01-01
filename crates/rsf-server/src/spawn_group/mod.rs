//! Vanilla's scene `SpawnGroup`s under lockstep: each `forceInitialSpawn` group's
//! `Invoke(SpawnInitial, 1)` from Awake and every puzzle reset's `ResetTick` cadence join the
//! start list, and SpawnInitial spawns as vanilla does, drawing at vanilla's sites — the
//! spawned entities' ServerInit draws included ([`spawn`], [`npc`]). Data =
//! `<rsf.truth>/spawngroups.json` (truth `spawngroups`, built for one world: `seed`/`size`).
//! Dungeons' `InitSpawnGroups` too, SpawnHandler's group tick ([`tick`]), NPC loadouts
//! ([`loadout`]), puzzle resets' objects ([`puzzle`]: the oil rig's [`boat`]s). Not yet: navmesh
//! sampling, AI brains.

pub mod anchored;
pub mod boat;
pub mod boat_ai;
mod chatter;
pub mod counters_port;
mod create;
mod data;
pub mod dungeon_cells;
mod dungeon_load;
mod dungeon_fields;
pub mod dungeon_fresh;
pub mod dungeon_grid;
pub mod dungeon_path_port;
pub mod dungeon_port;
pub mod group_port;
mod invokes;
pub mod jungle;
pub mod junk;
pub mod junk_buoyancy;
pub mod junk_misplaced;
pub mod junk_sink;
pub mod junk_water;
pub mod loadout;
pub mod map_scene;
pub mod members;
mod npc;
pub mod pinned;
pub mod puzzle;
pub(crate) mod puzzle_io;
pub mod puzzle_links;
pub mod puzzle_port;
pub mod puzzle_rad;
pub mod puzzle_scenario;
pub mod puzzle_tick;
pub(crate) mod spawn;
pub mod spawner_paths;
pub mod tick;
pub mod individual_port;
pub mod spawn_point_port;

use std::collections::HashMap;

use bevy_ecs::prelude::*;

pub use data::{Dwelling, Group};
pub use invokes::run;
pub use loadout::{NpcDefs, restored_kit};
pub use npc::{init_shared as npc_init_shared, position_tick_spawned, server_init_spawned as npc_server_init};
pub use members::{Instance, retire};
pub use npc::{DwellingGroups, KEEPER_TAG, awake, restored_dwelling, restored_server_init as npc_restored_server_init};
pub(crate) use create::create_in_as;
pub use spawn::{fill, spawn_initial, spawn_tick};
pub use puzzle::{puzzlereset_command, respawn_carried};
use crate::entity::invoke_handler::{InvokeAction, Key};

/// One live group: its data (world space), which points are free, and what it spawned.
#[derive(Debug, Clone)]
pub struct Live {
    pub def: Group,
    pub free: Vec<bool>,
    pub spawned: Vec<(Entity, u32)>,
    pub clock: Option<tick::Clock>,
    /// The entity an anchored group rides ([`anchored`]).
    pub anchor: Option<Entity>,
    /// The group's `attachToParent` entity (its dwelling): spawns are parented to it.
    pub attach: Option<Entity>,
    /// The entity whose prefab holds the group (a dwelling, a pile): its invokes' place and id.
    pub owner: Option<Entity>,
    /// `ObjectsRemoved`.
    pub objects_removed: i32,
}

impl Live {
    fn new(def: Group) -> Self {
        Self { free: vec![true; def.points.len()], def, spawned: Vec::new(), clock: None, anchor: None, attach: None, owner: None, objects_removed: 0 }
    }
}

#[derive(Resource, Debug, Default)]
pub struct SpawnGroups {
    pub live: Vec<Live>,
    pub dwellings: HashMap<u32, Dwelling>,
    pub dungeons: Vec<data::Dungeon>,
    pub individuals: Vec<tick::Individual>,
    pub boats: Vec<boat::Spawner>,
    /// A world without `InvokeHandler` (a window replay): the anchored groups' pending invokes as
    /// `(due, sender, method)` ([`anchored::run_later`]).
    pub later: Vec<(f32, Entity, &'static str)>,
}

/// The dungeon entity of `SpawnGroups::dungeons[i]`.
#[derive(Component, Debug, Clone, Copy)]
pub struct DungeonIndex(pub usize);

/// The invoke sender of group `live[i]` (no networkable: net id 0).
#[derive(Component, Debug, Clone, Copy)]
pub struct GroupSender(pub usize);

/// A puzzle reset's sender: cadence only (its resets are 30 min out).
#[derive(Component, Debug, Clone, Copy)]
pub struct Ticker;

#[derive(Resource, Debug, Default)]
struct Tickers(Vec<data::Ticker>);

type Parsed = Option<(std::path::PathBuf, std::sync::Arc<serde_json::Value>)>;

/// The boot's one parse of spawngroups.json (12 MB, three readers), until [`end_boot`]. Not a
/// resource: a new one mid-boot shifts archetype ids (`entity::net_cached`).
static BOOT: std::sync::Mutex<Parsed> = std::sync::Mutex::new(None);

pub(crate) fn read(world: &World) -> Option<std::sync::Arc<serde_json::Value>> {
    let truth = &world.resource::<crate::config::ServerConfig>().truth;
    let w = world.resource::<crate::world::WorldInfo>();
    let own = truth.join(format!("spawngroups.{}.{}.json", w.size, w.seed));
    let cached = BOOT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().filter(|(p, _)| *p == own).map(|(_, v)| v.clone());
    if let Some(v) = cached.or_else(|| work_out(world, world.get_resource())) {
        return Some(v);
    }
    let mut boot = BOOT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // older dumps wrote one world's groups as spawngroups.json (`load` checks its world)
    let path = if own.exists() { own } else { truth.join("spawngroups.json") };
    if let Some((_, v)) = boot.as_ref().filter(|(p, _)| *p == path) {
        return Some(v.clone());
    }
    match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|e| e.to_string())) {
        Ok(v) => {
            let v = std::sync::Arc::new(v);
            *boot = Some((path, v.clone()));
            Some(v)
        }
        Err(e) => {
            tracing::warn!("spawn groups: {}: {e} — none", path.display());
            None
        }
    }
}

/// The boot's first [`read`]; a map without its own dump gets [`map_scene`]'s. `layers`: the terrain is no resource
/// yet, and its topology decides which groups wake.
pub fn boot_json(world: &World, layers: Option<&crate::world::layers::TerrainLayers>) -> Option<std::sync::Arc<serde_json::Value>> {
    work_out(world, layers).or_else(|| read(world))
}

fn work_out(world: &World, layers: Option<&crate::world::layers::TerrainLayers>) -> Option<std::sync::Arc<serde_json::Value>> {
    let (layers, w) = (layers?, world.get_resource::<crate::world::WorldInfo>()?);
    let truth = &world.resource::<crate::config::ServerConfig>().truth;
    let own = truth.join(format!("spawngroups.{}.{}.json", w.size, w.seed));
    if own.exists() || !truth.join(map_scene::FILE).exists() {
        return None;
    }
    let v = std::sync::Arc::new(map_scene::build(world, layers)?);
    *BOOT.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((own, v.clone()));
    Some(v)
}

/// Drops [`read`]'s parse once the boot's readers are done.
pub fn end_boot() {
    *BOOT.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// spawngroups.json's NPC loadouts, before the save's shopkeepers init (`children::restored`):
/// prefab data, so any world's dump has them.
pub fn load_npc_defs(world: &mut World, json: &serde_json::Value) {
    let defs = loadout::NpcDefs::parse(json, world.resource::<crate::truth::StringPool>());
    world.insert_resource(defs);
}

/// Reads spawngroups.json's groups when it is for this world (none otherwise), then the scene
/// groups' Awake draws ([`npc::awake_scene`]).
pub fn load(world: &mut World, json: &serde_json::Value) {
    let d = data::parse(json,world.resource::<crate::truth::StringPool>());
    let w = world.resource::<crate::world::WorldInfo>();
    if (d.seed, d.size) != (w.seed, w.size) {
        return tracing::warn!("spawn groups: data is for world {}/{}, this is {}/{} — none", d.seed, d.size, w.seed, w.size);
    }
    let individuals = tick::parse_individuals(json,world.resource::<crate::truth::StringPool>());
    tracing::info!("spawn groups: {} scene groups, {} individual spawners, {} dwelling prefabs, {} puzzle resets", d.groups.len(), individuals.len(), d.dwellings.len(), d.tickers.len());
    // dungeon cells' groups follow the scene's (`data::dungeons`)
    let scene = d.dungeons.iter().flat_map(|x| &x.cells).flat_map(|c| c.1.iter().copied()).min().unwrap_or(d.groups.len());
    let live = d.groups.into_iter().map(Live::new).collect();
    world.insert_resource(SpawnGroups { live, dwellings: d.dwellings, dungeons: d.dungeons, individuals, boats: d.boats, later: Vec::new() });
    npc::awake_scene(world, scene);
    world.insert_resource(Tickers(d.tickers));
    dungeon_fresh::load(world, json);
}

/// The groups' half of PostServerLoad, after the restored world: saved dungeons regenerate.
pub fn post_server_load(world: &mut World) {
    if world.contains_resource::<SpawnGroups>() {
        dungeon_load::post_server_load(world);
    }
}

/// The start list's scene invokes (`determinism::start`): `(type, method, place, action)`.
pub fn boot_invokes(world: &mut World) -> Vec<(String, &'static str, String, InvokeAction)> {
    let mut out = Vec::new();
    let groups: Vec<(usize, Group, Option<Entity>)> = world.get_resource::<SpawnGroups>().map_or_else(Vec::new, |s| {
        let force = s.live.iter().enumerate().filter(|(_, l)| l.def.force_initial);
        force.map(|(i, l)| (i, l.def.clone(), l.owner)).collect()
    });
    for (i, g, owner) in groups {
        let method = if matches!(g.type_name.as_str(), "NPCSpawner" | "JunkpileNPCSpawner") { "NPCSpawner.SpawnInitial" } else { "SpawnGroup.SpawnInitial" };
        let (place, id) = owned_place(world, &g, owner).unwrap_or((g.place, 0));
        let sender = world.spawn((GroupSender(i), crate::determinism::census::CensusId(crate::determinism::census::place_id(&place)))).id();
        out.push((g.type_name, method, place, InvokeAction { id, ..action(sender, method, 1.0, -1.0, 0.0) }));
    }
    for (type_name, place, sender, repeat, random) in install_tickers(world) {
        puzzle::det_group_order(world, sender);
        let id = puzzle::tick_id(world, sender, &place);
        out.push((type_name, "PuzzleReset.ResetTick", place, InvokeAction { id, ..action(sender, "PuzzleReset.ResetTick", 0.0, repeat, random) }));
    }
    let dungeons: Vec<_> = world.get_resource::<SpawnGroups>().map_or_else(Vec::new, |s| s.dungeons.iter().map(|d| d.position).collect());
    for (i, at) in dungeons.into_iter().enumerate() {
        let Some((e, id, place)) = entity_at(world, at) else { continue };
        world.entity_mut(e).insert(DungeonIndex(i));
        // ProceduralDynamicDungeon.ServerInit: Invoke(InitSpawnGroups, 1)
        let method = "ProceduralDynamicDungeon.InitSpawnGroups";
        out.push(("ProceduralDynamicDungeon".into(), method, place, InvokeAction { id, ..action(e, method, 1.0, -1.0, 0.0) }));
    }
    out
}

/// The puzzle resets' and tickers' senders (once: consumes `Tickers`), each with its groups, reset
/// objects, saved puzzle fields and carrier link: `(type, place, sender, repeat, random)` for the
/// caller to queue `ResetTick` with. A window replay never queues it (the reset counters are not
/// saved, EVENTS.md § Puzzles) but `debug.puzzlereset` needs the senders.
pub fn install_tickers(world: &mut World) -> Vec<(String, String, Entity, f32, f32)> {
    let mut out = Vec::new();
    let Some(Tickers(tickers)) = world.remove_resource() else { return out };
    let live = world.resource::<SpawnGroups>().live.iter().map(|l| puzzle_links::GroupRef { place: l.def.place.clone(), handler: l.def.handler_index });
    let live: Vec<_> = live.collect();
    for t in tickers {
        let (place, on) = match t.on_entity {
            None => (t.place, None),
            Some(at) => match puzzle_links::carrier(world, at, t.class.as_deref()) {
                Some((e, _, p)) => (p.replacen('@', &format!("{}@", t.place), 1), Some(e)),
                None => {
                    tracing::warn!("spawn groups: no {} carrier at {at:?}", t.type_name);
                    continue;
                }
            },
        };
        let groups = puzzle_links::groups(&live, &t.groups);
        members::adopt_window(world, &groups);
        let resets = puzzle::reset_objects(world, &t.resets);
        let sender = world.spawn((Ticker, puzzle::Puzzle(groups), resets)).id();
        if let Some(mut cfg) = t.puzzle {
            let saved = on.and_then(|e| world.get::<crate::persist::disk::DiskOnly>(e)?.0.puzzle_reset.clone());
            if let Some(s) = saved {
                puzzle_tick::load(&mut cfg, &s);
            }
            world.entity_mut(sender).insert(puzzle_tick::Timer::new(*cfg));
        }
        if let Some(e) = on {
            world.entity_mut(e).insert(puzzle::PuzzleOf(sender));
        }
        out.push((t.type_name, place, sender, t.repeat, t.random));
    }
    out
}

/// The networked entities at exactly `at`: net id and place (`determinism::start::place`).
fn entities_at(world: &mut World, at: crate::math::Vec3) -> Vec<(Entity, u64, String)> {
    let mut q = world.query::<(Entity, &crate::entity::Networkable, &crate::entity::Transform)>();
    let same = |t: &crate::entity::Transform| [t.position.x, t.position.y, t.position.z].map(f32::to_bits) == [at.x, at.y, at.z].map(f32::to_bits);
    let place = |n: &crate::entity::Networkable, t| crate::determinism::start::place(world.resource::<crate::truth::StringPool>().name(n.prefab_id), t);
    q.iter(world).filter(|(_, _, t)| same(t)).map(|(e, n, t)| (e, n.id.0, place(n, t))).collect()
}

/// The first of [`entities_at`], for what stands alone at its point.
pub(super) fn entity_at(world: &mut World, at: crate::math::Vec3) -> Option<(Entity, u64, String)> {
    entities_at(world, at).into_iter().next()
}

/// tools/tap InvokeOrder.Where for a group inside an entity's prefab: the root GameObject is
/// named by the prefab path, the group's own position in world space; the key's id is the owner's.
/// A group sender's start-list site (`type/method/place`), as [`boot_invokes`] places it.
pub fn sender_site(world: &World, sender: Entity, method: &str) -> Option<String> {
    let GroupSender(i) = *world.get::<GroupSender>(sender)?;
    let live = world.get_resource::<SpawnGroups>()?.live.get(i)?;
    let place = owned_place(world, &live.def, live.owner).map_or_else(|| live.def.place.clone(), |p| p.0);
    Some(format!("{}/{method}/{place}", live.def.type_name))
}

fn owned_place(world: &World, g: &Group, owner: Option<Entity>) -> Option<(String, u64)> {
    let net = world.get::<crate::entity::Networkable>(owner?)?;
    let hierarchy = g.place.split('@').next().unwrap_or("");
    let root = world.resource::<crate::truth::StringPool>().name(net.prefab_id);
    let b = |v: f32| format!("{:08x}", v.to_bits());
    let p = g.position;
    Some((format!("/{root}{hierarchy}@{},{},{}", b(p.x), b(p.y), b(p.z)), net.id.0))
}

/// The census id of group `i`'s one-shot invokes (`census::CensusId`): its place's.
pub(crate) fn census_id(world: &World, i: usize) -> Option<crate::determinism::census::CensusId> {
    let l = world.get_resource::<SpawnGroups>()?.live.get(i)?;
    let place = owned_place(world, &l.def, l.owner).map_or_else(|| l.def.place.clone(), |p| p.0);
    Some(crate::determinism::census::CensusId(crate::determinism::census::place_id(&place)))
}

/// The spawn-group half of an entity's DestroyShared (a dwelling's own groups).
pub fn on_destroy(world: &mut World, e: Entity) {
    members::retire(world, e);
    npc::cleanup_spawned(world, e);
    junk_sink::on_destroy(world, e);
}

pub(crate) fn action(sender: Entity, method: &'static str, initial: f32, repeat: f32, random: f32) -> InvokeAction {
    InvokeAction { key: Key::named(sender, method), id: 0, initial, repeat, random }
}

/// A non-group `CreateEntity` + `Spawn` with a group spawn's ServerInit (an NPC's draws, loadout).
pub fn create_spawned(world: &mut World, prefab: u32, pos: crate::math::Vec3) -> Option<Entity> {
    create::create(world, prefab, pos, crate::spawn::quat::Quat::IDENTITY, false)
}

