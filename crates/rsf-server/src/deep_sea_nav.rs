//! Deep sea islands' nav meshes: `GenerateIslandNavMeshes` registers each island's
//! `IndependantNavmesh` (`npc::navbuild::runtime`), and `NPCSpawner`s wait (`Invoke(LateSpawn)`)
//! until the one they stand on is built. Without live NPC navigation an island's is ready at once.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::QueryFilter;

use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key};
use crate::npc::navbuild::runtime;
use crate::spawn_group::GroupSender;

/// `NPCSpawner.SpawnInitial`'s `Vis.Entities` mask for the island.
const ISLAND_MASK: i32 = 8_454_145;
pub const LATE_SPAWN: &str = "NPCSpawner.LateSpawn";

/// Per island prefab its `MonumentNavMesh`: `GetBounds().size` and the node's prefab-space
/// position (deepsea.json `islandNavMeshes`).
#[derive(Resource, Debug, Default)]
pub struct IslandNavs(HashMap<u32, ([f32; 3], [f32; 3])>);

/// An island `GenerateIslandNavMeshes` reached: its registered navmesh, `None` when it needs none
/// (inside the default navmesh) or navigation is off.
#[derive(Component, Debug)]
pub struct IslandNav(pub Option<usize>);

fn v3(v: &serde_json::Value) -> Option<[f32; 3]> {
    let f = |k: &str| v.get(k).and_then(serde_json::Value::as_f64).map(|x| x as f32);
    Some([f("x")?, f("y")?, f("z")?])
}

/// deepsea.json's `islandNavMeshes` as [`IslandNavs`].
pub fn load(world: &mut World, json: &serde_json::Value) {
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let navs = json.get("islandNavMeshes").and_then(|n| n.as_object()).into_iter().flatten();
    let navs = navs.filter_map(|(path, n)| Some((prefabs.id_of(path)?, (v3(n.get("size")?)?, v3(n.get("$position")?)?))));
    let navs = IslandNavs(navs.collect());
    world.insert_resource(navs);
}

/// The island's navmesh as `UpdateNavMeshAndWait` registers it; `None` inside the default
/// navmesh (`outsideDefaultNavmesh` false), without its data or live navigation.
fn island_nav(world: &mut World, island: Entity) -> Option<usize> {
    if !runtime::live(world) {
        return None;
    }
    let prefab = world.get::<crate::entity::Networkable>(island)?.prefab_id;
    let &(size, pos) = world.get_resource::<IslandNavs>()?.0.get(&prefab)?;
    let b = world.resource::<crate::npc::navbuild::queue::TileBuilder>();
    let at = crate::entity::bounds::position(world, island)?;
    if b.grid(None).p.bounds.contains([at.x, at.y, at.z]) {
        return None;
    }
    // TryGetComponent, else AddComponent (canMove/forceHiRes off)
    let (rot, can_move, hi) = b.prefab_nav(prefab).map_or(([0.0, 0.0, 0.0, 1.0], false, false), |p| (p.rotation, p.can_move, p.force_hi_res));
    let n = runtime::nav_at(world, island, pos, rot, size, can_move, hi)?;
    runtime::add(world, n, can_move)
}

pub const GENERATE_NAV_MESH: &str = "DeepSeaIsland.GenerateNavMesh";

#[crate::probe::hit]
/// port: DeepSeaIsland.GenerateNavMesh — with `AI.move` off it asks again in 5 s, else builds (UpdateNavMesh's
/// RustNav branch: [`update_nav_mesh`]).
pub fn generate_nav_mesh(world: &mut World, island: Entity) {
    if crate::npc::ai_move(world) {
        return update_nav_mesh(world, island);
    }
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.queue_add(InvokeAction { key: Key::named(island, GENERATE_NAV_MESH), id: 0, initial: 5.0, repeat: -1.0, random: 0.0 });
    }
}

#[crate::probe::hit]
/// port: MonumentNavMesh.UpdateNavMeshAndWait — RustNav: outside the default navmesh the island's
/// `IndependantNavmesh` takes `GetBounds().size` and is added (`AddNavmesh`); returns at once.
pub fn update_nav_mesh(world: &mut World, island: Entity) {
    let i = island_nav(world, island);
    let (b, ai) = (world.contains_resource::<crate::npc::navbuild::queue::TileBuilder>(), world.contains_resource::<crate::npc::brain::NpcAi>());
    tracing::debug!(target: "rsf_server::navbuild", "island nav {i:?} (builder {b}, ai {ai})");
    let mut e = world.entity_mut(island);
    e.insert(IslandNav(i));
    if let Some(i) = i {
        e.insert(runtime::OwnNav(i));
    }
}

/// The island within 10 m of `pos` when it is inside the deep sea (`Vis.Entities`' first).
fn island_at(world: &World, pos: rsf_physics::Vec3) -> Option<Entity> {
    if !crate::deep_sea::is_inside_deep_sea(pos) {
        return None;
    }
    let volume = rsf_physics::Volume::Sphere { center: pos, radius: 10.0 };
    let owners = world.resource::<crate::physics::Physics>().world.overlap_owners(&volume, &QueryFilter::mask(ISLAND_MASK));
    let islands = world.get_resource::<crate::deep_sea_open::Content>()?.0[crate::deep_sea_open::ISLANDS].clone();
    islands.into_iter().find(|&i| world.get::<crate::entity::Networkable>(i).is_some_and(|n| owners.contains(&n.id.0)))
}

#[crate::probe::hit]
/// port: NPCSpawner.WaitingForNavMesh — an island's `monumentNavMesh.IsBuilding` (building until
/// the generator reaches it), else the independent navmesh at the spawner; the default is built
/// except during a fresh world's InitialSpawn ([`DefaultNavBuilding`]).
pub fn waiting_for_nav_mesh(world: &World, pos: crate::math::Vec3) -> bool {
    if world.contains_resource::<DefaultNavBuilding>() {
        return true;
    }
    match island_at(world, rsf_physics::v3(pos.x, pos.y, pos.z)).map(|i| world.get::<IslandNav>(i)) {
        Some(None) => true,
        Some(Some(IslandNav(None))) => false,
        Some(Some(IslandNav(Some(n)))) => !runtime::is_built(world, *n),
        // DungeonNavmesh.NavReady is true with ai.useunitynavmesh off, so `!AI.move` is the last word
        None => runtime::building_at(world, [pos.x, pos.y, pos.z]).unwrap_or_else(|| !crate::npc::ai_move(world)),
    }
}

/// Present while a fresh world's InitialSpawn walks its groups, or SaveRestore.Load its records:
/// `RustNavigation`'s default navmesh is not built yet, so every NPCSpawner waits (vanilla fresh
/// boot: all spawn at f32 from LateSpawn, none in the walk; det-ai-short's restored dwellings
/// queue LateSpawn in 10 s).
#[derive(Resource)]
pub struct DefaultNavBuilding;

/// `Invoke(LateSpawn, delay)` on group `i`'s sender.
pub fn invoke_late_spawn(world: &mut World, i: usize, delay: f32) {
    let sender = world.query::<(Entity, &GroupSender)>().iter(world).find(|(_, g)| g.0 == i).map(|(e, _)| e);
    let sender = sender.unwrap_or_else(|| world.spawn(GroupSender(i)).id());
    if let Some(c) = crate::spawn_group::census_id(world, i) {
        world.entity_mut(sender).insert(c);
    }
    if world.resource::<crate::spawn_group::SpawnGroups>().live[i].anchor.is_some() {
        return crate::spawn_group::anchored::invoke(world, sender, LATE_SPAWN, delay);
    }
    let a = InvokeAction { key: Key::named(sender, LATE_SPAWN), id: 0, initial: delay, repeat: -1.0, random: 0.0 };
    // TODO(exact): no InvokeHandler outside lockstep, so a live server drops LateSpawn (fresh InitialSpawn's and restored dwellings' NPCs wait for the group tick)
    match world.get_resource_mut::<InvokeHandler>() {
        Some(mut h) => h.queue_add(a),
        None => crate::determinism::boot_queue::hold(world, a),
    }
}

#[crate::probe::hit]
/// port: NPCSpawner.LateSpawn — SpawnInitial once the mesh is built, else again in 5 s.
pub fn late_spawn(world: &mut World, sender: Entity) {
    let Some(GroupSender(i)) = world.get::<GroupSender>(sender).copied() else { return };
    let pos = world.resource::<crate::spawn_group::SpawnGroups>().live[i].def.position;
    if waiting_for_nav_mesh(world, pos) {
        invoke_late_spawn(world, i, 5.0);
    } else {
        crate::spawn_group::spawn_initial(world, i);
    }
}
