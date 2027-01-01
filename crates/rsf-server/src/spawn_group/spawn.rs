//! `SpawnGroup.SpawnInitial` → `Spawn`: the count, prefab and spawn point rolls, each location's
//! own draws, and the entity's creation through its ServerInit.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, v3};

use super::data::{Group, Point, PointKind};
use super::SpawnGroups;
use crate::math::Vec3;
use crate::rand;
use crate::spawn::quat::{FORWARD, Quat, add};
use crate::truth::Prefabs;

/// BaseSpawnPoint.DropToGround's `GetGroundInfo` mask.
pub(super) const GROUND_MASK: i32 = 1_235_288_065;
/// `ai.npc_junkpilespawn_chance`.
const NPC_JUNKPILE_SPAWN_CHANCE: f32 = 0.07;

fn def(world: &World, i: usize) -> Group {
    world.resource::<SpawnGroups>().live[i].def.clone()
}

/// The group's `SpawnInitial`: NPCSpawner's override, else SpawnGroup's.
pub fn spawn_initial(world: &mut World, i: usize) {
    let g = def(world, i);
    if g.type_name.ends_with("NPCSpawner") {
        npc_spawn_initial(world, i, &g);
    } else {
        group_spawn_initial(world, i, &g, false);
    }
}

#[crate::probe::hit]
/// port: NPCSpawner.SpawnInitial — `fillOnSpawn = shouldFillOnSpawn`; LateSpawn in 10 s while a
/// deep sea island's nav mesh builds (`deep_sea_nav`). The `npc_spawn_on_*` convars are vanilla's true.
fn npc_spawn_initial(world: &mut World, i: usize, g: &Group) {
    // TODO(exact): vanilla waits for the nav mesh before base.SpawnInitial's wantsInitialSpawn/isSpawnerActive check
    if !(g.wants_initial && g.active) {
        return;
    }
    if crate::deep_sea_nav::waiting_for_nav_mesh(world, g.position) {
        crate::deep_sea_nav::invoke_late_spawn(world, i, 10.0);
        return;
    }
    group_spawn_initial(world, i, g, g.fill_on_spawn);
}

#[crate::probe::hit]
/// port: SpawnGroup.SpawnInitial — `fill_on_spawn` is the protected `fillOnSpawn` (only NPCSpawner sets it).
fn group_spawn_initial(world: &mut World, i: usize, g: &Group, fill_on_spawn: bool) {
    if !(g.wants_initial && g.active) {
        return;
    }
    if fill_on_spawn {
        spawn(world, i, g.max_population);
    } else {
        spawn_tick(world, i);
    }
}

#[crate::probe::hit]
/// port: SpawnGroup.Spawn() — an active group's per-tick count; one recorded call each, ended with it.
pub fn spawn_tick(world: &mut World, i: usize) {
    const SITE: &str = "SpawnGroup.Spawn";
    let g = def(world, i);
    if g.active {
        let n = rand::range_int(world, SITE, g.num_min, g.num_max + 1);
        spawn(world, i, n);
        rand::end_call(world, SITE);
    }
}

#[crate::probe::hit]
/// port: SpawnGroup.Fill
pub fn fill(world: &mut World, i: usize) {
    let g = def(world, i);
    if g.active {
        spawn(world, i, g.max_population);
    }
}

/// The group's `Spawn(int)`: JunkpileNPCSpawner's override for a group with `UseSpawnChance`
/// (only that class serializes it), else SpawnGroup's.
fn spawn(world: &mut World, i: usize, n: i32) {
    let g = def(world, i);
    if g.use_spawn_chance && rand::value(world, "JunkpileNPCSpawner.Spawn") > NPC_JUNKPILE_SPAWN_CHANCE {
        return;
    }
    group_spawn(world, i, &g, n);
}

#[crate::probe::hit]
/// port: SpawnGroup.Spawn(int) — a generic point stays taken after `ObjectSpawned`.
/// port: JunkpileNPCSpawner.Spawn — the dispatcher's `ai.npc_junkpilespawn_chance` draw, then here.
fn group_spawn(world: &mut World, i: usize, g: &Group, n: i32) {
    let (alive, anchor) = {
        let l = &world.resource::<SpawnGroups>().live[i];
        (l.spawned.len() as i32, l.anchor)
    };
    if let Some(a) = anchor {
        super::anchored::place_colliders(world, a);
    }
    tracing::debug!(target: "rsf_server::spawn_group", "spawn group {i}: {n} wanted, {alive} alive of {} ({})", g.max_population, g.place);
    for _ in 0..n.min(g.max_population - alive) {
        let Some(prefab) = get_prefab(world, i) else { continue };
        if world.resource::<Prefabs>().get(prefab).is_none() {
            continue;
        }
        spawn_one(world, i, g, prefab, None);
    }
}

/// port: NPCSpawner.PostSpawnProcess
/// `SetParent(attachToParent, worldPositionStays)` (JunkPileWaterSpawner's too). A HumanNPC's
/// `AdditionalLosBlockingLayer` is its group's, read through `Instance` ([`super::members::los_blocking_layer`]);
/// so are an anchored spawner's `VirtualInfoZone` and `AStarGraph` (`npc::brain::spawner_nav`).
/// TODO(exact): a world spawner's `VirtualInfoZone` (Gen1 brains don't read npc::entity_zones) and `Path`;
/// 26139947's spawners set no `Loadouts` and no `UseStatModifiers`.
#[crate::probe::hit]
fn post_spawn_process(world: &mut World, e: Entity, attach: Option<Entity>) {
    attach_to_parent(world, e, attach);
}

fn attach_to_parent(world: &mut World, e: Entity, attach: Option<Entity>) {
    if let Some(p) = attach.filter(|&p| world.get_entity(p).is_ok()) {
        crate::children::parenting::set_parent(world, e, Some(p), 0, true, false);
    }
}

/// One spawn of `group_spawn`'s loop from the point roll on; `id`: vanilla's recorded uid.
pub(super) fn spawn_one(world: &mut World, i: usize, g: &Group, prefab: u32, id: Option<crate::entity::NetId>) -> Option<Entity> {
    let (anchor, attach) = {
        let l = &world.resource::<SpawnGroups>().live[i];
        (l.anchor, l.attach)
    };
    let (p, pos, rot) = get_spawn_point(world, i, prefab)?;
    let unsaved = g.block_saving && g.points[p].kind != PointKind::SpaceChecking;
    let e = super::create::create_in_as(world, id, prefab, pos, rot, unsaved, None)?;
    if let Some(a) = anchor {
        super::anchored::parent(world, a, e, pos, rot);
        // NPCPlayer.ServerInit's, dropped without a handler (`invoke_randomized`)
        if !crate::entity::invoke_lockstep::on_handler(world) {
            super::anchored::invoke(world, e, "NPCPlayer.EquipTest", 0.25);
        }
    }
    super::jungle::post_spawn_process(world, e, g.points[p].position);
    if g.type_name.ends_with("NPCSpawner") {
        post_spawn_process(world, e, attach);
    } else {
        attach_to_parent(world, e, attach);
    }
    world.entity_mut(e).insert(super::members::Instance { group: i, point: p });
    let mut s = world.resource_mut::<SpawnGroups>();
    let l = &mut s.live[i];
    l.spawned.push((e, prefab));
    if l.def.points[p].kind != PointKind::Radial {
        l.free[p] = false;
    }
    if let Some(fx) = g.points[p].effect.clone() {
        object_spawned_effect(world, e, &fx);
    }
    Some(e)
}

#[crate::probe::hit]
/// port: GenericSpawnPoint.ObjectSpawned's `spawnEffect` on the entity.
pub(super) fn object_spawned_effect(world: &mut World, e: Entity, fx: &str) {
    let up = rsf_physics::v3(0.0, 1.0, 0.0);
    crate::combat::effects::run_on(world, fx, e, 0, rsf_physics::Vec3::ZERO, up, 0, 0);
}

#[crate::probe::hit]
/// port: SpawnGroup.GetPrefab — `None` for an empty entry or when every weight is 0.
fn get_prefab(world: &mut World, i: usize) -> Option<u32> {
    let l = &world.resource::<SpawnGroups>().live[i];
    let has = |p: Option<u32>| l.spawned.iter().any(|s| Some(s.1) == p);
    let weights: Vec<(Option<u32>, i32)> =
        l.def.prefabs.iter().map(|&(p, w)| (p, if l.def.prevent_duplicates && has(p) { 0 } else { w })).collect();
    let sum: i32 = weights.iter().map(|w| w.1).sum();
    if sum == 0 {
        return None;
    }
    let mut r = rand::range(world, "SpawnGroup.GetPrefab", 0.0, sum as f32);
    for &(p, w) in &weights {
        r -= w as f32;
        if r <= 0.0 {
            return p;
        }
    }
    weights.last().and_then(|w| w.0)
}

#[crate::probe::hit]
/// port: SpawnGroup.GetSpawnPoint — the first free point from a random start. A prefab needing
/// the navmesh (`DoesRequireNavmeshToSpawn`) takes the point's 2 m navmesh sample, or tries the
/// next point. TODO: `HasPlayersIntersecting`. One recorded call of the site each (a point's
/// rotation draw nests in it), ended with the pick.
fn get_spawn_point(world: &mut World, i: usize, prefab: u32) -> Option<(usize, Vec3, Quat)> {
    let r = first_free_point(world, i, prefab);
    rand::end_call(world, SPAWN_POINT);
    r
}

const SPAWN_POINT: &str = "SpawnGroup.GetSpawnPoint";

fn first_free_point(world: &mut World, i: usize, prefab: u32) -> Option<(usize, Vec3, Quat)> {
    let l = &world.resource::<SpawnGroups>().live[i];
    let (points, free, anchor) = (l.def.points.clone(), l.free.clone(), l.anchor);
    let needs_nav = world.resource::<Prefabs>().get(prefab).is_some_and(|p| p.is("BaseNPC2")) || crate::npc::brain::events_api::requires_navmesh_to_spawn(world, prefab);
    let start = rand::range_int(world, SPAWN_POINT, 0, points.len() as i32) as usize;
    for p in (0..points.len()).map(|k| (start + k) % points.len()) {
        if !free[p] || (anchor.is_none() && !space_free(world, &points[p], prefab)) {
            tracing::debug!(target: "rsf_server::spawn_group", "spawn point {p} of group {i} taken (free {})", free[p]);
            continue;
        }
        let (pos, rot) = match anchor {
            Some(a) => super::anchored::location(world, a, &points[p])?,
            None => location(world, &points[p]),
        };
        if !needs_nav {
            return Some((p, pos, rot));
        }
        let hit = crate::npc::brain::events_api::navmesh_hit(world, pos, 2.0);
        tracing::debug!(target: "rsf_server::spawn_group", "spawn point {p} of group {i}: {pos:?} navmesh {hit:?}");
        if let Some(hit) = hit {
            return Some((p, hit, rot));
        }
    }
    None
}

#[crate::probe::hit]
/// port: SpaceCheckingSpawnPoint.IsAvailableTo → SpawnHandler.CheckBounds — no collider of the
/// mask (triggers too) in the prefab's bounds, scaled, at the point's own pose. TODO: anchored
/// points (cargo).
fn space_free(world: &World, p: &Point, prefab: u32) -> bool {
    p.bounds_check.is_none_or(|(custom, scale)| bounds_free(world, prefab, p.position, p.rotation, scale, custom.unwrap_or_else(|| crate::spawn::checks_port::handler_mask(world))))
}

/// `SpawnHandler.CheckBounds` with triggers (the spawn point callers' `UseGlobal`).
pub(crate) fn bounds_free(world: &World, prefab: u32, pos: Vec3, rot: Quat, scale: f32, mask: i32) -> bool {
    let Some(b) = world.resource::<Prefabs>().get(prefab).and_then(|i| i.bounds) else { return true };
    let rot = rsf_physics::Quat { x: rot.x, y: rot.y, z: rot.z, w: rot.w };
    let center = v3(pos.x, pos.y, pos.z) + crate::math::unity::rotate(rot, b.center * scale);
    let filter = QueryFilter { hit_triggers: true, ..QueryFilter::mask(mask) };
    !world.resource::<crate::physics::Physics>().world.check_box(center, b.extents * scale, rot, &filter)
}

#[crate::probe::hit]
/// port: GenericSpawnPoint.GetLocation
/// port: RadialSpawnPoint.GetLocation
fn location(world: &mut World, p: &Point) -> (Vec3, Quat) {
    if p.kind == PointKind::Radial {
        let (x, y) = rand::inside_unit_circle(world, "RadialSpawnPoint.GetLocation");
        let mut pos = add(p.position, Vec3::new(x * p.radius, 0.0, y * p.radius));
        // pinned: the census records this site (npcw1 f32/f160), its draws are vanilla's
        let mut axis = |r: Option<(f32, f32)>| r.map_or(0.0, |(lo, hi)| rand::range(world, "RadialSpawnPoint.GetRandomRotation", lo, hi));
        let euler = Vec3::new(axis(p.rot_ranges[0]), axis(p.rot_ranges[1]), axis(p.rot_ranges[2]));
        let mut rot = Quat::euler(euler);
        drop_to_ground(world, &mut pos, &mut rot);
        if let Some((lo, hi)) = p.y_offset {
            pos.y += rand::unpinned_range(world, "RadialSpawnPoint.GetLocation", lo, hi);
        }
        return (pos, rot);
    }
    let mut pos = p.position;
    let mut rot = p.rotation;
    if p.random_rot {
        let steps = crate::math::mathf::floor_to_int(360.0 / p.snap_degrees);
        let k = rand::range_int(world, "GenericSpawnPoint.GetRandomRotation", 0, steps);
        rot = rot * Quat::euler(Vec3::new(0.0, k as f32 * p.snap_degrees, 0.0));
    }
    if p.drop_to_ground {
        drop_to_ground(world, &mut pos, &mut rot);
    }
    (pos, rot)
}

#[crate::probe::hit]
/// port: BaseSpawnPoint.DropToGround — up to the terrain (outside terrain-ignore volumes: tunnels,
/// labs), then the ground ray.
pub(crate) fn drop_to_ground(world: &World, pos: &mut Vec3, rot: &mut Quat) {
    let phys = world.resource::<crate::physics::Physics>();
    if phys.world.terrain().is_some() && !phys.world.terrain_ignored(v3(pos.x, pos.y, pos.z), 0.01) {
        pos.y = pos.y.max(phys.world.terrain_height(pos.x, pos.z));
    }
    let origin = v3(pos.x, pos.y + 0.25, pos.z);
    if let Some(hit) = phys.world.raycast(origin, v3(0.0, -1.0, 0.0), 20.25, &QueryFilter::mask(GROUND_MASK)) {
        super::anchored::trace_ground_hit(phys, origin, &hit);
        *pos = Vec3::new(hit.point.x, hit.point.y, hit.point.z);
        *rot = Quat::look_rotation(*rot * FORWARD, Vec3::new(hit.normal.x, hit.normal.y, hit.normal.z));
    }
}

#[crate::probe::hit]
/// port: SpawnGroup.Clear — newest first, each spawn killed and its point freed (Retire).
pub(super) fn clear(world: &mut World, g: usize) {
    let spawned = std::mem::take(&mut world.resource_mut::<SpawnGroups>().live[g].spawned);
    for &(e, _) in spawned.iter().rev() {
        if world.get_entity(e).is_ok() {
            crate::entity::kill::kill(world, e);
        }
    }
    let mut s = world.resource_mut::<SpawnGroups>();
    s.live[g].free.iter_mut().for_each(|f| *f = true);
}
