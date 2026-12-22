//! The deep sea's portals: `SpawnEntrancePortals` (its ServerInit, after `KillAllPortals`): four
//! unsaved entrance portals at the world's edges, each a trigger scaled to its bounds; the open
//! state's one active entrance and its exit portal at the deep sea's edge.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::DeepSeaPortal;
use rsf_proto::generated::unityengine::Vector3;

use crate::base::flags::OPEN;
use crate::deployable::ctx;
use crate::entity::saved::Restored;
use crate::math::Vec3;

const PREFAB: &str = "assets/bundled/prefabs/deepsea/deepsea_portal.prefab";
const ENTRANCE: i32 = 1;
const EXIT: i32 = 2;
const DEPTH: f32 = 300.0;
const HEIGHT: f32 = 300.0;
/// `DeepSea.island_portal_terrain_distance` (server var, default).
const ISLAND_DISTANCE: f32 = 750.0;
/// `vehicle.world_boundary_force_start_distance - world_boundary_force_offset` (defaults).
const BOUNDARY: f32 = 100.0 - 25.0;
/// `DeepSeaBounds.size` (x = z).
const SEA_SIZE: f32 = 4000.0;

/// A portal's `PortalMode` and `PortalDirection` (server-side; not networked).
#[derive(Component, Debug, Clone, Copy)]
pub struct Portal {
    pub mode: i32,
    pub direction: i32,
}

fn saved_mode(world: &World, e: Entity) -> Option<i32> {
    world.get::<Restored>(e).and_then(|r| r.0.deep_sea_portal.as_ref().map(|p| p.portal_mode))
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "PortalDirection",
        read: |w, e| ctx::is(w, e, "DeepSeaPortal").then(|| crate::probe::V::Int(w.get::<Portal>(e).map_or(0, |p| p.direction).into())),
        set: Some(|w, e, v| {
            let direction = v.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or_else(|| format!("not an int: {v}"))?;
            let mode = saved_mode(w, e).ok_or("no saved portal")?;
            w.entity_mut(e).insert(Portal { mode, direction });
            Ok(())
        }),
    }
}

/// DeepSeaManager's portal statics as `DeepSeaPortal.InitBounds` (emitted, [`init_bounds`]) sets
/// them: each `Portal*Transform`'s position and `Portal*Bounds`; `None` is null / `default(OBB)`.
/// No resource until the first set; [`on_kill`] clears.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct PortalStatics {
    pub entrance_at: Option<Vec3>,
    pub entrance_bounds: Option<rsf_physics::vanilla::Obb>,
    pub exit_at: Option<Vec3>,
    pub exit_bounds: Option<rsf_physics::vanilla::Obb>,
}

/// port: DeepSeaPortal.DestroyShared — the statics' clears: an open entrance's, any exit's (the
/// `ServerPortals` removal is the entity leaving `portals`' query).
#[crate::probe::hit]
fn destroy_shared(world: &mut World, e: Entity, p: Portal) {
    let entrance = p.mode == ENTRANCE && ctx::has(world, e, OPEN);
    let Some(mut s) = world.get_resource_mut::<PortalStatics>() else { return };
    if entrance {
        (s.entrance_bounds, s.entrance_at) = (None, None);
    } else if p.mode == EXIT {
        (s.exit_bounds, s.exit_at) = (None, None);
    }
}

/// A killed portal's [`destroy_shared`].
pub fn on_kill(world: &mut World, e: Entity) {
    if let Some(p) = world.get::<Portal>(e).copied() {
        destroy_shared(world, e, p);
    }
}

use crate::emit::live::deep_sea::init_bounds;

#[crate::probe::hit]
/// port: DeepSeaManager.GetEntrancePortalBounds(CardinalDirection,float,float,float) (depth 300) — the center's distance from the
/// origin and the width.
pub fn entrance_bounds(size: f32) -> (f32, f32) {
    // ValidBounds' extents and half TerrainMeta.MarginSize: 1.5 world sizes (entity::valid_bounds)
    let half = 1.5 * size;
    ((size / 2.0 + ISLAND_DISTANCE).min(half - BOUNDARY - DEPTH / 2.0 - 60.0), half * 2.0)
}

/// `CardinalDirection` (1 North … 4 West) → its center on an axis at `d` and
/// `GetPortalDirection`'s yaw.
fn cardinal(direction: i32, d: f32) -> ((f32, f32), f32) {
    match direction {
        1 => ((0.0, d), 0.0),
        2 => ((d, 0.0), 90.0),
        3 => ((0.0, -d), 180.0),
        _ => ((-d, 0.0), 270.0),
    }
}

fn spawn(world: &mut World, at: Vec3, yaw: f32, scale: Vec3, portal: Portal) {
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(PREFAB) else { return };
    // `localScale` without `networkEntityScale`: only the trigger size is networked
    let local = crate::entity::bounds::EntityScale(scale.into());
    let Some(e) = crate::entity::spawn::create_prefab_with(world, None, prefab, at, Vec3::new(0.0, yaw, 0.0), Vec3::new(1.0, 1.0, 1.0), local) else { return };
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.deep_sea_portal = Some(Box::new(DeepSeaPortal { trigger_size: Vector3 { x: scale.x, y: scale.y, z: scale.z }, portal_mode: portal.mode }));
    }
    world.entity_mut(e).insert(portal);
    crate::persist::save_list::disable_saving(world, e);
    crate::lifecycle::server_init(world, e);
    init_bounds(world, e);
    crate::entity::network::send_network_update_immediate(world, e);
}

#[crate::probe::hit]
/// port: DeepSeaManager.SpawnEntrancePortals — North, East, South and West, each
/// `GetEntrancePortalBounds(direction, 300)`'s center facing outwards, scaled to its size.
pub fn spawn_entrance_portals(world: &mut World) {
    let (d, width) = entrance_bounds(world.resource::<crate::world::WorldInfo>().height.size());
    for direction in 1..=4 {
        let ((x, z), yaw) = cardinal(direction, d);
        spawn(world, Vec3::new(x, 0.0, z), yaw, Vec3::new(width, HEIGHT, DEPTH), Portal { mode: ENTRANCE, direction });
    }
}

fn portals(world: &mut World) -> Vec<(Entity, Portal)> {
    let mut all: Vec<(u64, Entity, Portal)> = world.query::<(Entity, &crate::entity::Networkable, &Portal)>().iter(world).map(|(e, n, p)| (n.id.0, e, *p)).collect();
    all.sort_unstable_by_key(|p| p.0);
    all.into_iter().map(|(_, e, p)| (e, p)).collect()
}

/// port: DeepSeaManager.FindPortals — the last open entrance and the last exit, both or none.
#[crate::probe::hit]
pub fn find_portals(world: &mut World) -> Option<(Entity, Entity)> {
    let (mut entrance, mut exit) = (None, None);
    for (e, p) in portals(world) {
        if p.mode == ENTRANCE && ctx::has(world, e, OPEN) {
            entrance = Some(e);
        } else if p.mode == EXIT {
            exit = Some(e);
        }
    }
    entrance.zip(exit)
}

/// A window's seeded portal (`populate::pin_live`) as `SpawnEntrancePortals` left it: its saved
/// `portalMode` and, by its side of the origin, its direction (server-side only).
pub fn adopt(world: &mut World, e: Entity) {
    let Some(mode) = saved_mode(world, e) else { return };
    let Some(p) = world.get::<crate::entity::Transform>(e).map(|t| t.position) else { return };
    let direction = if p.z.abs() >= p.x.abs() { if p.z >= 0.0 { 1 } else { 3 } } else if p.x >= 0.0 { 2 } else { 4 };
    world.entity_mut(e).insert(Portal { mode, direction });
    // its Load's
    init_bounds(world, e);
}

#[crate::probe::hit]
/// port: DeepSeaManager.DeactivateAllEntrancePortals
pub fn deactivate_all_entrance_portals(world: &mut World) {
    for (e, p) in portals(world) {
        if p.mode == ENTRANCE && ctx::has(world, e, OPEN) {
            ctx::set(world, e, OPEN, false);
            // its OnFlagsChanged's: a closed entrance leaves the statics as they were
            init_bounds(world, e);
        }
    }
}

#[crate::probe::hit]
/// port: DeepSeaManager.ActivateEntrancePortal — the active one's pose and width come back
/// (`PortalEntranceTransform`, `PortalEntranceBounds` via InitBounds).
pub fn activate_entrance_portal(world: &mut World, direction: i32) -> Option<(Vec3, f32)> {
    deactivate_all_entrance_portals(world);
    let (e, _) = portals(world).into_iter().find(|(_, p)| p.mode == ENTRANCE && p.direction == direction)?;
    ctx::set(world, e, OPEN, true);
    init_bounds(world, e);
    let pos = world.get::<crate::entity::Transform>(e)?.position;
    // the prefab's unit bounds scaled by the portal's width
    let width = world.get::<Restored>(e).and_then(|r| r.0.deep_sea_portal.as_ref().map(|p| p.trigger_size.x))?;
    Some((pos, width))
}

#[crate::probe::hit]
/// port: DeepSeaManager.SpawnExitPortal — `GetExitPortalBounds(exit, 300, 300, 150)` from the
/// manager's position; returns the portal's position (`PortalExitTransform`).
pub fn spawn_exit_portal(world: &mut World, manager: Vec3, exit: i32) -> Vec3 {
    let ((x, z), yaw) = cardinal(exit, SEA_SIZE / 2.0 - DEPTH / 2.0);
    let at = Vec3::new(x + manager.x, manager.y, z + manager.z);
    spawn(world, at, yaw, Vec3::new(SEA_SIZE, HEIGHT, DEPTH), Portal { mode: EXIT, direction: exit });
    at
}

#[crate::probe::hit]
/// port: DeepSeaManager.KillExitPortal
pub fn kill_exit_portal(world: &mut World) {
    if let Some((e, _)) = portals(world).into_iter().find(|(_, p)| p.mode == EXIT) {
        crate::entity::kill::kill(world, e);
    }
}
