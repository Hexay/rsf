//! A fresh world's portal dungeon: a HalloweenDungeon population spawn makes its
//! ProceduralDynamicDungeon in a free dungeon network group, which draws its seed, generates the
//! grid (cells, their groups awake, colliders), spawns the exit portal, then its cells' nested
//! entities (OnParentSpawning). InitSpawnGroups runs at +1 s through `SpawnGroups::dungeons`
//! (`boot_invokes`). Data: truth spawngroups.json's dungeon prefab and cell prefab records.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, v3};
use rsf_proto::generated::global::NetworkableId;
use serde_json::Value;

use super::data::{quat, vec};
use super::dungeon_cells::{DungeonCells, cell_path};
use super::{SpawnGroups, dungeon_grid, npc};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep;
use crate::events::portal;
use crate::math::Vec3;
use crate::spawn::quat::Quat;
use crate::truth::{Prefabs, StringPool};

/// `ProceduralDynamicDungeon.NetworkGroupFloorHeight`.
const FLOOR_HEIGHT: f32 = 25.0;

#[derive(Debug, Clone)]
struct DungeonPrefab {
    exit_portal: u32,
    resolution: i32,
    spacing: f32,
    /// `cellPrefabReferences`' paths.
    cells: Vec<String>,
}

impl DungeonPrefab {
    /// This dungeon's own cell for the mine tunnels' `path` (`cell_path`): the Xmas set has the same
    /// shapes under `xmas_` names, its west T-junction spelled `nsw`.
    fn cell<'a>(&'a self, path: &'a str) -> &'a str {
        let shape = |p: &str| p.rsplit('/').next().unwrap_or(p).trim_start_matches("xmas_").replace("_nsw.", "_nws.");
        let want = shape(path);
        self.cells.iter().find(|c| shape(c) == want).map_or(path, String::as_str)
    }
}

#[derive(Debug, Clone, Default)]
struct CellPrefab {
    /// Nested entities, prefab-local poses, in `GetComponentsInChildren` order.
    entities: Vec<(u32, Vec3, Quat)>,
    exit_point: Option<(Vec3, Quat)>,
}

#[derive(Resource, Debug, Default)]
pub struct FreshDungeons {
    dungeons: HashMap<u32, DungeonPrefab>,
    cells: HashMap<u32, CellPrefab>,
}

/// spawngroups.json's dungeon prefabs (`dungeons[].prefab`) and cell prefabs (`prefabs[]` of type
/// ProceduralDungeonCell); none in an older dump.
pub fn load(world: &mut World, json: &Value) {
    let pool = world.resource::<StringPool>();
    let arr = |v: &'_ Value, k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut f = FreshDungeons::default();
    for d in arr(json, "dungeons") {
        let (Some(p), Some(x)) = (d.get("prefab").and_then(Value::as_str), d.get("exitPortalPrefab").and_then(Value::as_str)) else { continue };
        let num = |k: &str| d.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let cells = arr(&d, "cellPrefabs").iter().filter_map(|c| c.as_str().map(str::to_owned)).collect();
        f.dungeons.insert(pool.get(p), DungeonPrefab { exit_portal: pool.get(x), resolution: num("gridResolution") as i32 /* as-ok: JSON decode */, spacing: num("gridSpacing") as f32, cells });
    }
    for c in arr(json, "prefabs").iter().filter(|p| p.get("$type").and_then(Value::as_str) == Some("ProceduralDungeonCell")) {
        let Some(path) = c.get("path").and_then(Value::as_str) else { continue };
        let entities = arr(c, "entities").iter().filter_map(|e| Some((pool.get(e.get("prefab")?.as_str()?), vec(e, "$position"), quat(e, "$rotation")))).collect();
        let exit_point = c.get("exitPoint").filter(|x| !x.is_null()).map(|x| (vec(x, "$position"), quat(x, "$rotation")));
        f.cells.insert(pool.get(path), CellPrefab { entities, exit_point });
    }
    if !f.dungeons.is_empty() {
        world.insert_resource(f);
    }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x + b.x, a.y + b.y, a.z + b.z)
}

fn stored(q: Quat) -> crate::entity::bounds::StoredRotation {
    crate::entity::bounds::StoredRotation::new(rsf_physics::quat(q.x, q.y, q.z, q.w))
}

fn is(world: &World, e: Entity, t: &str) -> bool {
    world.get::<crate::entity::Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is(t))
}

fn fresh(world: &World, e: Entity) -> bool {
    world.get_resource::<FreshDungeons>().is_some()
        && world.get::<crate::persist::load::SavedRecord>(e).is_none()
        && !world.contains_resource::<crate::stability::LoadingSave>()
}

pub const CHECK_BLOCKED: &str = "HalloweenDungeon.CheckBlocked";

/// The portal's or the dungeon's ServerInit.
pub fn init(world: &mut World, e: Entity) {
    if is(world, e, "HalloweenDungeon") {
        server_init(world, e);
    } else if is(world, e, "ProceduralDynamicDungeon") {
        dungeon_server_init(world, e);
    }
}

/// port: HalloweenDungeon.ServerInit — not loading a save: `timeAlive = Random.Range(0, 60)`, then
/// SpawnSubEntities. TODO: Update's lifetime/radiation.
#[crate::probe::hit]
fn server_init(world: &mut World, e: Entity) {
    if fresh(world, e) {
        let alive = crate::rand::unpinned_range(world, "HalloweenDungeon.ServerInit", 0.0, 60.0);
        // TODO(exact): Update adds each frame's deltaTime; only a disk save runs it on (`persist::clocks`)
        portal::set_io(world, e, |io| io.generic_float2 = alive);
        spawn_sub_entities(world, e);
    }
    // a running server's snapshot: vanilla ran its ServerInit before the window
    let live_save = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    if !(live_save && world.contains_resource::<crate::stability::LoadingSave>()) {
        invoke_lockstep::invoke_spawning(world, e, Invoke::DungeonCheckBlocked, 0.25);
    }
}

/// [`CHECK_BLOCKED`]'s run at `localEntryExitPos`, dropped to the ground (10 m, any layer) and up 0.05.
/// TODO(exact): vanilla drops it in ServerInit, on the world as it stood then.
pub fn check_blocked(world: &mut World, e: Entity) {
    let Some(local) = crate::deployable::ctx::field_point(world, e, "localEntryExitPos") else { return };
    let (pos, rot) = crate::entity::bounds::world_frame(world, e);
    let mut at = pos + rot.rotate(local);
    let from = at + v3(0.0, 0.25, 0.0);
    if let Some(hit) = world.resource::<crate::physics::Physics>().world.raycast(from, v3(0.0, -1.0, 0.0), 10.25, &QueryFilter::mask(-1)) {
        at = hit.point;
    }
    crate::events::seasonal_port::check_blocked(world, e, at + v3(0.0, 0.05, 0.0));
}

/// port: HalloweenDungeon.PostServerLoad — `timeAlive += Random.Range(0, 60)` on the loaded
/// record (`persist::clocks::advance` runs it on from there). Not on a running server's save.
#[crate::probe::hit]
pub fn portal_post_server_load(world: &mut World, e: Entity) {
    let live_save = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    if live_save || !is(world, e, "HalloweenDungeon") {
        return;
    }
    let add = crate::rand::range(world, "HalloweenDungeon.PostServerLoad", 0.0, 60.0);
    if let Some(io) = world.get_mut::<crate::entity::saved::Restored>(e).and_then(|r| r.into_inner().0.io_entity.as_deref_mut()) {
        io.generic_float2 += add;
    }
}

/// `HalloweenDungeon.dungeonPrefab`'s path.
pub fn dungeon_prefab(world: &World, portal: Entity) -> Option<&str> {
    crate::deployable::ctx::prefab(world, portal).filter(|p| p.is("HalloweenDungeon"))?.io.as_ref()?.get("dungeonPrefab")?.as_str()
}

/// port: HalloweenDungeon.SpawnSubEntities — the dungeon at `TryFindFreeNetworkGroup`'s point,
/// identity rotation; its Spawn's OnParentSpawning spawns the cells' nested entities.
/// The dungeon's record takes `mapOffset`, the two portals' records their link.
#[crate::probe::hit]
fn spawn_sub_entities(world: &mut World, portal: Entity) {
    let Some(prefab) = dungeon_prefab(world, portal).map(|p| world.resource::<StringPool>().get(p)) else { return };
    let Some(at) = try_find_free_network_group(world) else { return };
    let Some(d) = crate::entity::spawn::create_entity(world, prefab, at, Vec3::ZERO) else { return };
    link_portals(world, portal, d, at);
    let cells = world.get::<DungeonCells>(d).map(|c| c.0.clone()).unwrap_or_default();
    for (cell, pos) in cells {
        let ents = world.resource::<FreshDungeons>().cells.get(&cell).map(|c| c.entities.clone()).unwrap_or_default();
        for (p, local, rot) in ents {
            let r = stored(rot);
            let one = Vec3::new(1.0, 1.0, 1.0);
            if let Some(n) = crate::entity::spawn::create_entity_scaled(world, p, add(pos, local), r.euler, one, r) {
                crate::children::parenting::set_parent(world, n, Some(d), 0, true, false);
            }
        }
    }
}

/// SpawnSubEntities' `mapOffset` and the two `BasePortal.LinkPortal`s, in the entities' records.
fn link_portals(world: &mut World, portal: Entity, dungeon: Entity, at: Vec3) {
    let Some(from) = world.get::<crate::entity::Transform>(portal).map(|t| t.position) else { return };
    let mut exit = NetworkableId(0);
    portal::set_dungeon(world, dungeon, |d| {
        d.map_offset = rsf_proto::generated::unityengine::Vector3 { x: from.x - at.x, y: from.y - at.y, z: from.z - at.z };
        exit = d.exit_portal_id;
    });
    let id = NetworkableId(crate::deployable::ctx::net_id(world, dungeon));
    portal::set_io(world, portal, |io| io.generic_ent_ref3 = id);
    let exit = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(exit.0)).copied();
    let Some(exit) = exit else { return };
    portal::link(world, portal, exit);
    portal::link(world, exit, portal);
}

/// port: ProceduralDynamicDungeon.TryFindFreeNetworkGroup — the first dungeon-layer cell (layers
/// 10–14, z-major) over the terrain not holding a dungeon: its centre, 25 m above its floor.
#[crate::probe::hit]
fn try_find_free_network_group(world: &mut World) -> Option<Vec3> {
    let half = world.resource::<crate::world::WorldInfo>().size as f32 * 0.5;
    let used: Vec<u32> = world.query::<(Entity, &crate::entity::Networkable)>().iter(world).filter(|(e, _)| is(world, *e, "ProceduralDynamicDungeon")).filter_map(|(_, n)| n.group).collect();
    let grid = world.resource::<crate::entity::visibility::VisibilityGrid>();
    (10..15).find_map(|layer| grid.dungeon_cells(layer, -half, half).into_iter().find(|(id, _)| !used.contains(id)).map(|(_, c)| Vec3::new(c.x, c.y + FLOOR_HEIGHT, c.z)))
}

/// port: ProceduralDynamicDungeon.ServerInit (not loading): `baseseed = seed = Random.Range(0,
/// 12345567)`, DoGeneration, the exit portal at the entrance cell's `exitPointHack`.
/// TODO: CreateAIZ, the monument navmesh build.
#[crate::probe::hit]
fn dungeon_server_init(world: &mut World, e: Entity) {
    if !fresh(world, e) {
        return;
    }
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(def) = world.resource::<FreshDungeons>().dungeons.get(&prefab).cloned() else { return };
    let seed = crate::rand::unpinned_range_int(world, "ProceduralDynamicDungeon.ServerInit", 0, 12_345_567) as u32;
    let Some(pos) = world.get::<crate::entity::Transform>(e).map(|t| t.position) else { return };
    portal::set_dungeon(world, e, |d| d.seed = seed);
    crate::persist::save_list::note_could_save(world, e);
    let entrance = do_generation(world, e, pos, &def, seed);
    let exit = entrance.and_then(|(cell, at)| Some((world.resource::<FreshDungeons>().cells.get(&cell)?.exit_point?, at)));
    if let Some(((local, rot), at)) = exit {
        let r = stored(rot);
        let exit = crate::entity::spawn::create_entity_scaled(world, def.exit_portal, add(at, local), r.euler, Vec3::new(1.0, 1.0, 1.0), r);
        let id = exit.map_or(0, |x| crate::deployable::ctx::net_id(world, x));
        portal::set_dungeon(world, e, |d| d.exit_portal_id = NetworkableId(id));
    }
}

/// A loaded dungeon's `baseseed` (what `ProceduralDynamicDungeon.Load` takes), from its restored
/// record (`Save` networks it, so it is not disk-only).
pub fn saved_seed(world: &World, e: Entity) -> Option<u32> {
    world.get::<crate::entity::saved::Restored>(e)?.0.procedural_dungeon.as_ref().map(|d| d.seed)
}

/// port: ProceduralDynamicDungeon.PostServerLoad → DoGeneration from each loaded dungeon's saved
/// seed (`dungeon_cells` keeps truth's cells for one without). Runs once the spawn groups load,
/// so its cells' groups awake into them. An older dump without the dungeon's prefab record takes
/// the class defaults (`gridResolution` 6, `gridSpacing` 12).
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let at: Vec<Vec3> = world.resource::<SpawnGroups>().dungeons.iter().map(|d| d.position).collect();
    for pos in at {
        let Some((e, ..)) = super::entity_at(world, pos) else { continue };
        let Some(seed) = saved_seed(world, e) else { continue };
        let Some(def) = def_of(world, e) else { continue };
        do_generation(world, e, pos, &def, seed);
        let cells = world.get::<DungeonCells>(e).map_or(0, |c| c.0.len());
        tracing::debug!(target: "rsf_server::spawn_group", "dungeon at {pos:?}: {cells} cells from saved seed {seed}");
    }
}

fn def_of(world: &World, e: Entity) -> Option<DungeonPrefab> {
    let prefab = world.get::<crate::entity::Networkable>(e)?.prefab_id;
    let def = world.get_resource::<FreshDungeons>().and_then(|f| f.dungeons.get(&prefab).cloned());
    Some(def.unwrap_or(DungeonPrefab { exit_portal: 0, resolution: 6, spacing: 12.0, cells: Vec::new() }))
}

/// The dungeon `e`'s `gridResolution`.
pub fn resolution(world: &World, e: Entity) -> Option<i32> {
    def_of(world, e).map(|d| d.resolution)
}

/// The dungeon `e`'s `gridSpacing`.
pub fn spacing(world: &World, e: Entity) -> Option<f32> {
    def_of(world, e).map(|d| d.spacing)
}

/// port: ProceduralDynamicDungeon.DoGeneration → GenerateGrid: the cells (each cell's groups awake
/// in `spawnedCells` order), their colliders, the dungeon record InitSpawnGroups walks. The
/// entrance cell's prefab and position.
#[crate::probe::hit]
fn do_generation(world: &mut World, e: Entity, pos: Vec3, def: &DungeonPrefab, seed: u32) -> Option<(u32, Vec3)> {
    let h = def.resolution as f32 * def.spacing * 0.5;
    let origin = Vec3::new(pos.x - h, pos.y, pos.z - h);
    let grid = dungeon_grid::generate(seed, def.resolution);
    let at = |(l, m, _): &dungeon_grid::Cell| Vec3::new(origin.x + *l as f32 * def.spacing, origin.y, origin.z + *m as f32 * def.spacing);
    let positions: Vec<Vec3> = grid.iter().map(at).collect();
    let mut cells = Vec::new();
    let mut record = Vec::new();
    let mut entrance = None;
    for (c, &p) in grid.iter().zip(&positions) {
        let prefab = world.resource::<StringPool>().get(def.cell(&cell_path(&positions, p, c.2, def.spacing)));
        let groups = world.resource::<SpawnGroups>().dwellings.get(&prefab).map(|d| d.groups.clone()).unwrap_or_default();
        // InitSpawnGroups spawns them: no forced SpawnInitial, not SpawnHandler's
        let groups: Vec<_> = groups.into_iter().map(|g| super::data::Group { force_initial: false, registered: false, ..g }).collect();
        let live = npc::awake(world, &groups, p, Quat::IDENTITY);
        record.push((p, live));
        cells.push((prefab, p));
        if c.2 && entrance.is_none() {
            entrance = Some((prefab, p));
        }
    }
    world.entity_mut(e).insert(DungeonCells(cells));
    crate::entity::colliders::rebuild_colliders(world, e);
    let mut s = world.resource_mut::<SpawnGroups>();
    let d = super::data::Dungeon { position: pos, entrance: entrance.map(|x| x.1), cells: record };
    let bits = |v: Vec3| [v.x, v.y, v.z].map(f32::to_bits);
    match s.dungeons.iter_mut().find(|x| bits(x.position) == bits(pos)) {
        Some(x) => *x = d,
        None => s.dungeons.push(d),
    }
    entrance
}
