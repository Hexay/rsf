//! A loaded deep sea: `DeepSeaManager.PostServerLoad`'s open branch (rad volumes, portals, island
//! nav meshes; `StartServerTick` is [`crate::deep_sea::server_init`]), and `ServerIslands` /
//! `ServerFloatingCities` ([`Content`]) as their entities' ServerInit fills them. Ghost ships
//! join only at generation, so a loaded one is in no list (as in vanilla).

use bevy_ecs::prelude::*;

use crate::base::flags::OPEN;
use crate::deep_sea_life::OpenState;
use crate::deep_sea_open::{Content, ISLANDS, OpenInfo, opposite};
use crate::deployable::ctx;
use crate::probe::V;

const FLOATING_CITIES: usize = 0;

/// `RestoreIslandNavMeshes`' coroutine: islands done and the frame it last yielded on.
#[derive(Component, Debug)]
pub struct RestoringNav {
    done: usize,
    after: u64,
}

// a ClientVar (default true) the server never sets; PostServerLoad's closure reads it
crate::probe::inventory::submit! {
    crate::watch::Static { path: "RgbEffects.Enabled", read: |_| V::Bool(true), set: None }
}

fn int(v: &crate::vector::Json) -> Result<i64, String> {
    v.as_i64().ok_or_else(|| format!("not an int: {v}"))
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "ExitPortalDirection",
        read: |w, e| ctx::is(w, e, "DeepSeaManager").then(|| V::Int(w.get::<OpenInfo>(e).map_or(0, |o| o.exit).into())),
        set: Some(|w, e, v| {
            let exit = i32::try_from(int(v)?).map_err(|e| e.to_string())?;
            let placed = w.get::<OpenInfo>(e).map_or(0, |o| o.placed);
            w.entity_mut(e).insert(OpenInfo { exit, placed });
            Ok(())
        }),
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "nextWipeStepIndex",
        read: |w, e| ctx::is(w, e, "DeepSeaManager").then(|| V::Int(w.get::<OpenState>(e).map_or(0, |s| s.next_step as i64))),
        set: Some(|w, e, v| {
            let next = usize::try_from(int(v)?).map_err(|e| e.to_string())?;
            set_next_step(w, e, next);
            Ok(())
        }),
    }
}

fn set_next_step(world: &mut World, e: Entity, next_step: usize) {
    match world.get_mut::<OpenState>(e) {
        Some(mut s) => s.next_step = next_step,
        None => {
            world.entity_mut(e).insert(OpenState { next_step, wipe_radiation: None });
        }
    }
}

/// A live save's `nextWipeStepIndex`: the steps its ticks reached (`timeLeft` ≥ `TimeToWipe`;
/// sorted descending).
fn steps_reached(world: &World, e: Entity) -> usize {
    let t = crate::deep_sea::var(world, e, 0).map_or(0.0, f32::from_le_bytes);
    world.get_resource::<crate::deep_sea_life::LifeDefs>().map_or(0, |d| d.steps.iter().take_while(|s| t > 0.0 && t <= s.time_left).count())
}

/// `ListHashSet.TryAdd` on a `Content` slot.
pub fn try_add(world: &mut World, slot: usize, e: Entity) {
    let mut c = world.get_resource_or_insert_with(Content::default);
    if !c.0[slot].contains(&e) {
        c.0[slot].push(e);
    }
}

/// A floating city's or island's ServerInit (`lifecycle::server_init`); the island's is
/// `ServerIslands.Add` (its spawn groups: `deep_sea_spawners::server_init`).
pub fn server_init(world: &mut World, e: Entity) {
    if ctx::is(world, e, "DeepSeaFloatingCity") {
        floating_city_server_init(world, e);
    } else if ctx::is(world, e, "DeepSeaIsland") {
        island_server_init(world, e);
    } else if ctx::is(world, e, "GhostShip") {
        // GhostShip.ServerInit's `spawnedMapMarker`; its DoServerDestroy kills it
        crate::deep_sea_markers::spawn_map_marker(world, e);
    }
}

#[crate::probe::hit(vector = city_server_init_vector)]
/// port: DeepSeaFloatingCity.ServerInit — `ServerFloatingCities.Add`, its map marker. TODO: baked
/// shore vectors.
fn floating_city_server_init(world: &mut World, e: Entity) {
    try_add(world, FLOATING_CITIES, e);
    crate::deep_sea_markers::spawn_map_marker(world, e);
}

#[crate::probe::hit(vector = island_server_init_vector)]
/// port: DeepSeaIsland.ServerInit — `ServerIslands.Add`, its map marker (spawn groups:
/// `deep_sea_spawners::server_init`). TODO: baked shore vectors.
fn island_server_init(world: &mut World, e: Entity) {
    try_add(world, ISLANDS, e);
    crate::deep_sea_markers::spawn_map_marker(world, e);
}

/// A ServerInit over the bench's mid-ServerInit save: the base chain's
/// `couldSaveOriginally = enableSaving` (`lifecycle::server_init`) first.
fn server_init_vector(world: &mut World, v: &crate::vector::Vector, init: fn(&mut World, Entity)) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::FromProbe;
    let e = Entity::from_probe(&mut crate::vector::Cx::new(world, v), "this")?;
    crate::persist::save_list::note_could_save(world, e);
    init(world, e);
    Ok(None)
}

pub fn city_server_init_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    server_init_vector(world, v, floating_city_server_init)
}

pub fn island_server_init_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    server_init_vector(world, v, island_server_init)
}

/// `Mathf.RoundToInt(TerrainMeta.LootAxisAngle / 90f) + 1`: the angle is `World.Seed`'s first
/// `SeedRandom.Range(0, 4)` × 90.
fn loot_axis_direction(world: &World) -> i32 {
    crate::gather::tree::seed_range(world.resource::<crate::world::WorldInfo>().seed, 0, 4) + 1
}

/// After a save loads (`lifecycle::init_restored`). A replayed window's save was live: vanilla
/// ran no PostServerLoad there, but has the volumes and the step index its ticks reached.
pub fn post_server_load(world: &mut World) {
    let Some(e) = crate::deep_sea::instance(world) else { return };
    if !world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        manager_post_server_load(world, e);
    } else if ctx::has(world, e, OPEN) {
        if world.get::<crate::deep_sea_rad::RadVolumes>(e).is_none() {
            crate::deep_sea_rad::create_rad_volumes(world, e);
        }
        if world.get::<OpenState>(e).is_none() {
            let next = steps_reached(world, e);
            set_next_step(world, e, next);
        }
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.PostServerLoad — the open branch; `nextWipeStepIndex` is not saved, so a
/// loaded one is the field default 0.
pub fn manager_post_server_load(world: &mut World, e: Entity) {
    if !ctx::has(world, e, OPEN) {
        return;
    }
    if world.get::<crate::deep_sea_rad::RadVolumes>(e).is_none() {
        crate::deep_sea_rad::create_rad_volumes(world, e);
    }
    if world.get::<OpenState>(e).is_none() {
        world.entity_mut(e).insert(OpenState::default());
    }
    if crate::deep_sea::entrance_direction(world, e) == 0 {
        let d = loot_axis_direction(world);
        crate::deep_sea::set_entrance_direction(world, e, d);
    }
    let entrance = crate::deep_sea::entrance_direction(world, e);
    crate::deep_sea_portals::activate_entrance_portal(world, entrance);
    let exit = opposite(entrance);
    let placed = world.get::<OpenInfo>(e).map_or(0, |o| o.placed);
    world.entity_mut(e).insert(OpenInfo { exit, placed });
    let manager = world.get::<crate::entity::Transform>(e).map_or(crate::math::Vec3::new(0.0, 0.0, 0.0), |t| t.position);
    crate::deep_sea_portals::spawn_exit_portal(world, manager, exit);
    restore_island_nav_meshes(world, e);
}

#[crate::probe::hit]
/// port: DeepSeaManager.RestoreIslandNavMeshes — `GenerateIslandNavMeshes` as a coroutine: the
/// first island now, each next one a frame later.
fn restore_island_nav_meshes(world: &mut World, e: Entity) {
    step(world, e, 0);
}

fn step(world: &mut World, e: Entity, mut done: usize) {
    if crate::deep_sea_open::generate_island_nav_meshes(world, &mut done) {
        let after = world.resource::<crate::sim::SimTime>().frame;
        world.entity_mut(e).insert(RestoringNav { done, after });
    }
}

/// Mid-frame: the nav restore's due resume.
pub fn mid_frame(world: &mut World, e: Entity) {
    let frame = world.resource::<crate::sim::SimTime>().frame;
    if world.get::<RestoringNav>(e).is_some_and(|r| frame > r.after)
        && let Some(r) = world.entity_mut(e).take::<RestoringNav>()
    {
        step(world, e, r.done);
    }
}
