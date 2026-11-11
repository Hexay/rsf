//! `DeepSeaManager.SpawnEntrancePortals` (its ServerInit, after `KillAllPortals`): four unsaved
//! entrance portals at the world's edges, each a trigger scaled to its bounds. Not ported: the
//! exit portals and activation (`ActivateEntrancePortal`), which need the open state.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::DeepSeaPortal;
use rsf_proto::generated::unityengine::Vector3;

use crate::entity::saved::Restored;
use crate::math::Vec3;

const PREFAB: &str = "assets/bundled/prefabs/deepsea/deepsea_portal.prefab";
const ENTRANCE: i32 = 1;
const DEPTH: f32 = 300.0;
const HEIGHT: f32 = 300.0;
/// `DeepSea.island_portal_terrain_distance` (server var, default).
const ISLAND_DISTANCE: f32 = 750.0;
/// `vehicle.world_boundary_force_start_distance - world_boundary_force_offset` (defaults).
const BOUNDARY: f32 = 100.0 - 25.0;

#[crate::probe::hit]
/// port: DeepSeaManager.GetEntrancePortalBounds(depth 300) — the center's distance from the
/// origin and the width.
fn entrance_bounds(size: f32) -> (f32, f32) {
    // ValidBounds' extents and half TerrainMeta.MarginSize: 1.5 world sizes (entity::valid_bounds)
    let half = 1.5 * size;
    ((size / 2.0 + ISLAND_DISTANCE).min(half - BOUNDARY - DEPTH / 2.0 - 60.0), half * 2.0)
}

#[test]
fn entrance_portals_sit_where_vanillas_do_on_a_1000_world() {
    assert_eq!(entrance_bounds(1000.0), (1215.0, 3000.0));
}

#[crate::probe::hit]
/// port: DeepSeaManager.SpawnEntrancePortals — North, East, South and West, each
/// `GetEntrancePortalBounds(direction, 300)`'s center facing outwards, scaled to its size.
pub fn spawn_entrance_portals(world: &mut World) {
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(PREFAB) else { return };
    let (d, width) = entrance_bounds(world.resource::<crate::world::WorldInfo>().height.size());
    let scale = Vec3::new(width, HEIGHT, DEPTH);
    for (pos, yaw) in [((0.0, d), 0.0), ((d, 0.0), 90.0), ((0.0, -d), 180.0), ((-d, 0.0), 270.0)] {
        let at = Vec3::new(pos.0, 0.0, pos.1);
        let Some(e) = crate::entity::spawn::create_prefab(world, prefab, at, Vec3::new(0.0, yaw, 0.0), scale) else { return };
        if let Some(mut r) = world.get_mut::<Restored>(e) {
            r.0.deep_sea_portal = Some(Box::new(DeepSeaPortal {
                trigger_size: Vector3 { x: scale.x, y: scale.y, z: scale.z },
                portal_mode: ENTRANCE,
            }));
        }
        crate::persist::save_list::disable_saving(world, e);
        crate::lifecycle::server_init(world, e);
        crate::entity::network::send_network_update_immediate(world, e);
    }
}
