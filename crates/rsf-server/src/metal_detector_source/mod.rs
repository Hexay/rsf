//! `MetalDetectorSource`: a hidden marker the MetalDetectorSource population spawns; after a
//! short delay it picks 2–4 buried sub-source spots around itself and dies when none is valid.
//! TODO: Save's spawn locations, RemoveSource (digging a spot up).

mod watch;

use bevy_ecs::prelude::*;

use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::{Networkable, Transform, kill};
use crate::math::Vec3;
use crate::physics::Physics;
use crate::truth::Prefabs;

/// metal_detector_source.entity's fields (truth entities.json).
const MIN_SOURCES: i32 = 2;
const MAX_SOURCES: i32 = 5;
const RADIUS: (f32, f32) = (4.0, 8.0);
const RADIUS_BUFFER: f32 = 1.0;
/// `metaldetectorsource.timeoutduration`, `.attemptspersubsourcespawn`, `.mindistancebetweensubsources`.
const TIMEOUT: f32 = 7200.0;
const ATTEMPTS: i32 = 5;
const MIN_DISTANCE: f32 = 1.5;
const PLACEMENT_MASK: i32 = 8_388_608;
const BLOCK_MASK: i32 = 1_075_904_769;

#[derive(Component, Debug, Clone, Default)]
pub struct MetalDetectorSource {
    pub radius: f32,
    pub locations: Vec<Vec3>,
}

#[crate::probe::hit]
/// port: MetalDetectorSource.ServerInit
pub fn server_init(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    if !world.resource::<Prefabs>().get(prefab).is_some_and(|i| i.is("MetalDetectorSource")) {
        return;
    }
    // Gotcha: vanilla sets it before Spawn's UpdateNetworkGroup, so no subscriber gets a destroy.
    world.entity_mut(e).insert(crate::entity::saved::LimitNetworking);
    to_limbo_unannounced(world, e);
    let radius = crate::rand::unpinned_range(world, "MetalDetectorSource.ServerInit", RADIUS.0, RADIUS.1);
    // vanilla leaves SpawnLocations as they are; only SpawnSources clears them
    let locations = world.get_mut::<MetalDetectorSource>(e).map(|mut m| std::mem::take(&mut m.locations)).unwrap_or_default();
    world.entity_mut(e).insert(MetalDetectorSource { radius, locations });
    reset_timeout(world, e);
    let delay = crate::rand::unpinned_range(world, "MetalDetectorSource.ServerInit", 0.1, 1.5);
    invoke_randomized(world, e, "MetalDetectorSource.SpawnSources", delay, -1.0, 0.0);
}

/// The limitNetworking setter's UpdateNetworkGroup (limited → limbo). Vanilla's runs in ServerInit,
/// before Spawn gives the entity any group, so no viewer hears of it; ours already holds its
/// spawn group, which therefore changes silently (no destroys, no group change).
fn to_limbo_unannounced(world: &mut World, e: Entity) {
    let limbo = crate::entity::visibility::LIMBO_GROUP;
    let Some(mut net) = world.get_mut::<Networkable>(e) else { return };
    let (id, old) = (net.id, net.group.replace(limbo));
    let mut groups = world.resource_mut::<crate::entity::groups::Groups>();
    if let Some(o) = old.filter(|&o| o != limbo) {
        groups.leave(o, id);
    }
    groups.join(limbo, id);
    crate::entity::net_cache::invalidate(world, e);
}

#[crate::probe::hit]
/// port: MetalDetectorSource.ResetTimeout
fn reset_timeout(world: &mut World, e: Entity) {
    crate::entity::invoke_handler::cancel_invoke(world, e, "MetalDetectorSource.Timeout");
    let t = TIMEOUT * crate::rand::unpinned_range(world, "MetalDetectorSource.ResetTimeout", 0.8, 1.2);
    invoke_randomized(world, e, "MetalDetectorSource.Timeout", t, -1.0, 0.0);
}

#[crate::probe::hit]
/// port: MetalDetectorSource.SpawnSources
/// port: MetalDetectorSource.KillIfNoSources
pub fn spawn_sources(world: &mut World, e: Entity) {
    let Some(mut s) = world.get::<MetalDetectorSource>(e).cloned() else { return };
    let Some(origin) = world.get::<Transform>(e).map(|t| t.position) else { return };
    s.locations.clear();
    let n = crate::rand::range_int(world, "MetalDetectorSource.SpawnSources", MIN_SOURCES, MAX_SOURCES);
    for _ in 0..n {
        try_spawn_source(world, &mut s, origin);
    }
    let none = s.locations.is_empty();
    world.entity_mut(e).insert(s);
    if none {
        kill::kill(world, e);
    } else {
        world.entity_mut(e).insert(crate::entity::NetworkDirty);
    }
}

#[crate::probe::hit]
/// port: MetalDetectorSource.TrySpawnSource
fn try_spawn_source(world: &mut World, s: &mut MetalDetectorSource, origin: Vec3) {
    for _ in 0..ATTEMPTS {
        let (x, z) = crate::rand::inside_unit_circle(world, "MetalDetectorSource.TrySpawnSource");
        let r = s.radius - RADIUS_BUFFER;
        let pos = Vec3::new(origin.x + x * r, origin.y, origin.z + z * r);
        if let Some(p) = validate(world, s, origin, pos) {
            s.locations.push(p);
            return;
        }
    }
}

#[crate::probe::hit]
/// port: MetalDetectorSource.ValidateSourcePosition — the ground point under `pos`.
fn validate(world: &World, s: &MetalDetectorSource, origin: Vec3, pos: Vec3) -> Option<Vec3> {
    let phys = world.resource::<Physics>();
    let filter = rsf_physics::QueryFilter::mask(PLACEMENT_MASK);
    let from = Vec3::new(pos.x, pos.y + 1.0, pos.z);
    let hit = phys.world.raycast(from.into(), rsf_physics::v3(0.0, -1.0, 0.0), 4.0, &filter)?;
    let p = Vec3::new(hit.point.x, hit.point.y, hit.point.z);
    let sqr = |l: &Vec3| crate::math::unity::sqr_magnitude(rsf_physics::v3(p.x - l.x, p.y - l.y, p.z - l.z));
    if s.locations.iter().any(|l| sqr(l) < MIN_DISTANCE * MIN_DISTANCE) {
        return None;
    }
    let up = Vec3::new(p.x, p.y + 4.0, p.z);
    let game = phys.game();
    let clear = game.line_of_sight(p.into(), up.into(), BLOCK_MASK, 0.0, 0.0, None)
        && game.line_of_sight(origin.into(), p.into(), BLOCK_MASK, 0.0, 0.0, None);
    clear.then_some(p)
}
