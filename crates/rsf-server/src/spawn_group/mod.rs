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
mod data;
pub mod junk;
mod loadout;
mod members;
mod npc;
mod puzzle;
mod puzzle_io;
pub mod puzzle_rad;
pub mod puzzle_scenario;
pub mod puzzle_tick;
mod spawn;
pub mod tick;

use std::collections::HashMap;

use bevy_ecs::prelude::*;

pub use data::{Dwelling, Group};
pub use loadout::{NpcDefs, restored_kit};
pub use npc::server_init_spawned as npc_server_init;
pub use members::Instance;
pub use npc::{DwellingGroups, awake};
pub use spawn::{fill, spawn_tick};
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
}

impl Live {
    fn new(def: Group) -> Self {
        Self { free: vec![true; def.points.len()], def, spawned: Vec::new(), clock: None, anchor: None }
    }
}

#[derive(Resource, Debug, Default)]
pub struct SpawnGroups {
    pub live: Vec<Live>,
    pub dwellings: HashMap<u32, Dwelling>,
    pub dungeons: Vec<data::Dungeon>,
    pub individuals: Vec<tick::Individual>,
    pub boats: Vec<boat::Spawner>,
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

fn read(world: &World) -> Option<serde_json::Value> {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("spawngroups.json");
    match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::warn!("spawn groups: {}: {e} — none", path.display());
            None
        }
    }
}

/// spawngroups.json's NPC loadouts, before the save's shopkeepers init (`children::restored`):
/// prefab data, so any world's dump has them.
pub fn load_npc_defs(world: &mut World) {
    if let Some(json) = read(world) {
        let defs = loadout::NpcDefs::parse(&json, world.resource::<crate::truth::StringPool>());
        world.insert_resource(defs);
    }
}

/// Reads spawngroups.json's groups when it is for this world; none otherwise.
pub fn load(world: &mut World) {
    let Some(json) = read(world) else { return };
    let d = data::parse(&json, world.resource::<crate::truth::StringPool>());
    let w = world.resource::<crate::world::WorldInfo>();
    if (d.seed, d.size) != (w.seed, w.size) {
        return tracing::warn!("spawn groups: data is for world {}/{}, this is {}/{} — none", d.seed, d.size, w.seed, w.size);
    }
    let individuals = tick::parse_individuals(&json, world.resource::<crate::truth::StringPool>());
    tracing::info!("spawn groups: {} scene groups, {} individual spawners, {} dwelling prefabs, {} puzzle resets", d.groups.len(), individuals.len(), d.dwellings.len(), d.tickers.len());
    let live = d.groups.into_iter().map(Live::new).collect();
    world.insert_resource(SpawnGroups { live, dwellings: d.dwellings, dungeons: d.dungeons, individuals, boats: d.boats });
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
    for (type_name, place, sender, repeat, random) in install_tickers(world) {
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
    for t in world.remove_resource::<Tickers>().unwrap_or_default().0 {
        let (place, on) = match t.on_entity {
            None => (t.place, None),
            Some(at) => match entity_at(world, at) {
                Some((e, _, p)) => (p, Some(e)),
                None => {
                    tracing::warn!("spawn groups: no {} carrier at {at:?}", t.type_name);
                    continue;
                }
            },
        };
        let groups: Vec<usize> = {
            let live = &world.resource::<SpawnGroups>().live;
            t.groups.iter().filter_map(|p| live.iter().position(|l| &l.def.place == p)).collect()
        };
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

/// The networked entity at exactly `at`: its net id and place (`determinism::start::place`).
fn entity_at(world: &mut World, at: crate::math::Vec3) -> Option<(Entity, u64, String)> {
    let mut q = world.query::<(Entity, &crate::entity::Networkable, &crate::entity::Transform)>();
    let same = |t: &crate::entity::Transform| [t.position.x, t.position.y, t.position.z].map(f32::to_bits) == [at.x, at.y, at.z].map(f32::to_bits);
    let (e, net, t) = q.iter(world).find(|(_, _, t)| same(t))?;
    Some((e, net.id.0, crate::determinism::start::place(world.resource::<crate::truth::StringPool>().name(net.prefab_id), t)))
}

/// The spawn-group half of an entity's DestroyShared (a dwelling's own groups).
pub fn on_destroy(world: &mut World, e: Entity) {
    members::retire(world, e);
    npc::cleanup_spawned(world, e);
}

pub(crate) fn action(sender: Entity, method: &'static str, initial: f32, repeat: f32, random: f32) -> InvokeAction {
    InvokeAction { key: Key { sender, method }, id: 0, initial, repeat, random }
}

/// A non-group `CreateEntity` + `Spawn` with a group spawn's ServerInit (an NPC's draws, loadout).
pub fn create_spawned(world: &mut World, prefab: u32, pos: crate::math::Vec3) -> Option<Entity> {
    spawn::create(world, prefab, pos, crate::spawn::quat::Quat::IDENTITY, false)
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
        "PuzzleReset.ResetTick" => {
            puzzle_tick::reset_tick(world, sender);
            true
        }
        "PuzzleReset.RespawnGroups" => {
            puzzle::respawn_groups(world, sender);
            true
        }
        "ElectricGenerator.ForcePuzzleReset" => {
            puzzle::force_reset(world, sender);
            true
        }
        "LootFill.DelayFill" => {
            crate::loot::fill::delay_fill(world, sender);
            true
        }
        "BoatAI.SetupInternal" => {
            boat::setup_internal(world, sender);
            true
        }
        "BaseVehicle.AIDriverUpdateLoop" => {
            boat_ai::driver_update_loop(world, sender);
            true
        }
        "BoatAI.TargetCheck" => {
            if let Some(b) = world.get::<boat::BoatAi>(sender).map(|a| a.boat) {
                boat_ai::target::target_check(world, b);
            }
            true
        }
        "ScientistNPC.PlayRadioChatter" => {
            chatter::play_radio_chatter(world, sender);
            true
        }
        "ScientistNPC.IdleCheck" => {
            chatter::idle_check(world, sender);
            true
        }
        crate::npc::brain::TICK_MOVEMENT => {
            crate::npc::brain::tick_movement(world, sender);
            true
        }
        crate::npc::brain::TRIGGER_DOWN => {
            crate::npc::brain::trigger_down(world, sender);
            true
        }
        crate::npc::brain::STRIKE => {
            crate::npc::brain::strike(world, sender);
            true
        }
        crate::npc::brain::SERVER_THINK => {
            crate::npc::brain::server_think(world, sender);
            true
        }
        "NPCPlayer.EquipTest" => {
            crate::npc::equip::equip_weapon(world, sender);
            true
        }
        "HumanNPC.LightCheck" => {
            crate::npc::equip::light_check(world, sender);
            true
        }
        "ProceduralDynamicDungeon.InitSpawnGroups" => {
            if let Some(DungeonIndex(i)) = world.get::<DungeonIndex>(sender).copied() {
                init_spawn_groups(world, i);
            }
            true
        }
        _ => false,
    }
}

#[crate::probe::hit]
/// port: ProceduralDynamicDungeon.InitSpawnGroups — every cell's groups but the entrance's (20 m).
fn init_spawn_groups(world: &mut World, i: usize) {
    let d = world.resource::<SpawnGroups>().dungeons[i].clone();
    for (at, groups) in &d.cells {
        let near = d.entrance.is_some_and(|e| {
            let (x, y, z) = (e.x - at.x, e.y - at.y, e.z - at.z);
            (x * x + y * y + z * z).sqrt() < 20.0
        });
        if !near {
            groups.iter().for_each(|&g| spawn::spawn_tick(world, g));
        }
    }
}
