//! The deep sea's `IDeepSeaSpawner`s (islands, ghost ships; docs/server/EVENTS.md § Deep sea):
//! their `_spawnGroups` (truth deepsea.json `spawners`, prefab space) awake when they spawn, and
//! `DeepSeaManager.TriggerSpawnGroups` as a stage of the opening's coroutine.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use crate::deployable::ctx;
use crate::spawn::quat::Quat;
use crate::spawn_group::{DwellingGroups, Group, SpawnGroups};

/// `DeepSea.spawngroups_spawninterval`, `entities_spawninterval` (server vars, default).
const GROUP_INTERVAL: f32 = 0.15;
const ENTITY_INTERVAL: f32 = 5.0;
/// `DeepSea.loot_scale`, `loot_respawn_scale` (server vars, default).
const LOOT_SCALE: f32 = 1.0;
const LOOT_RESPAWN_SCALE: f32 = 1.0;

/// truth deepsea.json `spawners`: each island's and ghost ship's `_spawnGroups`, prefab space.
#[derive(Resource, Debug, Default, Clone)]
pub struct SpawnerDefs(pub HashMap<u32, Vec<Group>>);

/// A spawner's `_spawnGroups` (live indices).
#[derive(Component, Debug, Clone)]
pub struct Spawner(pub Vec<usize>);

/// deepsea.json's `spawners` as [`SpawnerDefs`].
pub fn load(world: &mut World, json: &serde_json::Value) {
    let mut defs = HashMap::new();
    for (path, groups) in json.get("spawners").and_then(|s| s.as_object()).into_iter().flatten() {
        let Some(id) = world.resource::<crate::truth::Prefabs>().id_of(path) else { continue };
        let pool = world.resource::<crate::truth::StringPool>();
        let list = groups.as_array().into_iter().flatten().map(|g| crate::spawn_group::anchored::parse(g, pool)).collect();
        defs.insert(id, list);
    }
    world.insert_resource(SpawnerDefs(defs));
}

fn path(place: &str) -> &str {
    place.trim_start_matches('/').split('@').next().unwrap_or("")
}

#[crate::probe::hit]
/// port: DeepSeaIsland.ServerInit / GhostShip.ServerInit's groups — an island's `_spawnGroups`
/// awake (SpawnGroup.Awake at instantiate); a ghost ship's are its JunkPile's
/// ([`crate::spawn_group::junk::spawn_whole`]), taken in `_spawnGroups` order (markers: `deep_sea_markers`).
pub fn server_init(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let defs = world.get_resource::<SpawnerDefs>().and_then(|d| d.0.get(&prefab)).cloned().unwrap_or_default();
    world.init_resource::<SpawnGroups>();
    let live = if ctx::is(world, e, "GhostShip") {
        let all = crate::spawn_group::junk::spawn_whole(world, e);
        let groups = world.resource::<SpawnGroups>();
        defs.iter().filter_map(|d| all.iter().copied().find(|&i| path(&groups.live[i].def.place) == path(&d.place))).collect()
    } else {
        let Some(tf) = world.get::<crate::entity::Transform>(e).copied() else { return };
        crate::spawn_group::awake(world, &defs, tf.position, Quat::euler(tf.rotation))
    };
    world.entity_mut(e).insert(Spawner(live));
}

#[crate::probe::hit]
/// port: DeepSeaManager.IsRespawnVariant
fn is_respawn_variant(g: &Group) -> bool {
    path(&g.place).ends_with("_Respawn")
}

#[crate::probe::hit]
/// port: DeepSeaManager.ApplyPopulationScale
fn apply_population_scale(world: &mut World, i: usize, scale: f32) {
    if scale == 1.0 {
        return;
    }
    let g = &mut world.resource_mut::<SpawnGroups>().live[i].def;
    let s = |n: i32| crate::math::cast::f32_i32((n as f32 * scale).round()).max(0);
    (g.max_population, g.num_min, g.num_max) = (s(g.max_population), s(g.num_min), s(g.num_max));
}

/// The coroutine's next wait.
pub enum Wait {
    Seconds(f32),
    Frame,
    Done,
}

/// `TriggerSpawnGroups` in progress: the spawner, its next group, and an island's dwelling cursor
/// (group, spawn, dwelling group).
#[derive(Debug, Clone)]
pub struct Trigger {
    spawners: Vec<Entity>,
    s: usize,
    g: usize,
    dwell: Option<(usize, usize, usize)>,
}

impl Trigger {
    /// `GetAllDeepSeaEntities`' spawners: the islands, then the ghost ships (list order).
    pub fn new(islands: &[Entity], ghost_ships: &[Entity]) -> Self {
        Self { spawners: islands.iter().chain(ghost_ships).copied().collect(), s: 0, g: 0, dwell: None }
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.TriggerSpawnGroups with the island and ship ones
/// nested (they resume in the same frame): runs to the next wait.
/// port: DeepSeaIsland.TriggerSpawnGroups
/// port: GhostShip.TriggerSpawnGroups
/// port: DeepSeaIsland.TriggerDwellingSpawnGroups
pub fn step(world: &mut World, t: &mut Trigger) -> Wait {
    if let Some(&e) = t.spawners.get(t.s) {
        let groups = world.get::<Spawner>(e).map(|s| s.0.clone()).unwrap_or_default();
        if t.dwell.is_none() {
            while let Some(&i) = groups.get(t.g) {
                t.g += 1;
                let (respawn, any, wants) = {
                    let l = &world.resource::<SpawnGroups>().live[i];
                    (is_respawn_variant(&l.def), !l.spawned.is_empty(), l.def.wants_initial)
                };
                apply_population_scale(world, i, if respawn { LOOT_RESPAWN_SCALE } else { LOOT_SCALE });
                if !respawn && (!any || !wants) {
                    crate::spawn_group::spawn_tick(world, i);
                    return Wait::Seconds(GROUP_INTERVAL);
                }
            }
            if ctx::is(world, e, "DeepSeaIsland") {
                t.dwell = Some((0, 0, 0));
            }
        }
        if let Some(c) = t.dwell.as_mut()
            && dwelling_step(world, &groups, c)
        {
            return Wait::Frame;
        }
        (t.s, t.g, t.dwell) = (t.s + 1, 0, None);
        return Wait::Seconds(ENTITY_INTERVAL);
    }
    Wait::Done
}

#[crate::probe::hit]
/// port: DeepSeaIsland.TriggerDwellingSpawnGroups — the next spawned dwelling's group to Fill
/// (`true`: filled, wait a frame); `false` when none is left.
fn dwelling_step(world: &mut World, groups: &[usize], c: &mut (usize, usize, usize)) -> bool {
    while let Some(&g) = groups.get(c.0) {
        let spawned: Vec<Entity> = world.resource::<SpawnGroups>().live[g].spawned.iter().map(|s| s.0).collect();
        while let Some(&e) = spawned.get(c.1) {
            let inner = dwelling_groups(world, e);
            while let Some(&i) = inner.get(c.2) {
                c.2 += 1;
                let (respawn, any, wants) = {
                    let l = &world.resource::<SpawnGroups>().live[i];
                    (is_respawn_variant(&l.def), !l.spawned.is_empty(), l.def.wants_initial)
                };
                apply_population_scale(world, i, if respawn { LOOT_RESPAWN_SCALE } else { LOOT_SCALE });
                if !respawn && !any && !wants {
                    crate::spawn_group::fill(world, i);
                    return true;
                }
            }
            (c.1, c.2) = (c.1 + 1, 0);
        }
        (c.0, c.1, c.2) = (c.0 + 1, 0, 0);
    }
    false
}

/// A spawned NPCDwelling's `spawnGroups` (live indices); none for anything else.
fn dwelling_groups(world: &World, e: Entity) -> Vec<usize> {
    let (Some(DwellingGroups(live)), Some(n)) = (world.get::<DwellingGroups>(e), world.get::<crate::entity::Networkable>(e)) else { return Vec::new() };
    let Some(d) = world.resource::<SpawnGroups>().dwellings.get(&n.prefab_id) else { return Vec::new() };
    d.spawn_groups.iter().filter_map(|&k| live.get(k).copied()).collect()
}

/// tools/tap ScenarioDeepSea's group spawn lines: per spawner, each group's spawns
/// `<netid> <Type> <prefabID> <group> <point>` (`<group>.<inner>` for a dwelling's).
pub fn dump_lines(world: &mut World, spawners: &[Entity]) -> Vec<String> {
    let mut out = Vec::new();
    for &e in spawners {
        let groups = world.get::<Spawner>(e).map(|s| s.0.clone()).unwrap_or_default();
        for (k, &g) in groups.iter().enumerate() {
            spawn_lines(world, g, &k.to_string(), &mut out);
        }
    }
    out
}

fn spawn_lines(world: &World, g: usize, label: &str, out: &mut Vec<String>) {
    let spawned = world.resource::<SpawnGroups>().live[g].spawned.clone();
    for (e, prefab) in spawned {
        let Some(n) = world.get::<crate::entity::Networkable>(e) else { continue };
        let ty = world.resource::<crate::truth::Prefabs>().get(prefab).map_or("?", |i| i.type_name.as_str());
        let point = world.get::<crate::spawn_group::Instance>(e).map_or(-1, |i| i.point as i64);
        let mut line = format!("{} {ty} {prefab} {label} {point}", n.id.0);
        if let Some(s) = world.get::<crate::events::excavator_signal::SignalComputer>(e) {
            line += &format!(" {} 0x{:08x}", crate::deployable::ctx::flags(world, e), s.charge.to_bits());
        }
        out.push(line);
        for (k, &inner) in dwelling_groups(world, e).iter().enumerate() {
            spawn_lines(world, inner, &format!("{label}.{k}"), out);
        }
    }
}
