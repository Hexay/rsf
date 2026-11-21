//! `DeepSeaManager.GetEntrancePortalBounds` (all parameters), `ResetTimeToNextOpening`,
//! `FillVehicleWhitelist` and `DeepSeaPortal.Save`. Breadth pass: unwired; the live portals are
//! `deep_sea_portals`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::protobuf::{DeepSeaPortal as ProtoPortal, Entity as ProtoEntity};
use rsf_proto::generated::unityengine::Vector3;

/// The convars and world sizes `GetEntrancePortalBounds` reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PortalBoundsInputs {
    /// `ValidBounds.worldBounds.extents`.
    pub world_extents: Vec3,
    /// `TerrainMeta.MarginSize`.
    pub margin_size: Vec3,
    /// `TerrainMeta.Size.x`.
    pub terrain_size_x: f32,
    /// `vehicle.world_boundary_force_start_distance` and `world_boundary_force_offset`.
    pub boundary_start: f32,
    pub boundary_offset: f32,
    /// `DeepSea.island_portal_terrain_distance`.
    pub island_distance: f32,
}

/// port: DeepSeaManager.GetEntrancePortalBounds — `(center, size)`; `None` (default Bounds) for
/// a direction outside North..West.
#[crate::probe::hit]
pub fn get_entrance_portal_bounds(i: &PortalBoundsInputs, direction: i32, depth: f32, height: f32, offset: f32) -> Option<(Vec3, Vec3)> {
    let half = v3(i.margin_size.x / 2.0, i.margin_size.y / 2.0, i.margin_size.z / 2.0);
    let num2 = i.world_extents.x.min(i.world_extents.z).min(half.x.min(half.z));
    let num3 = i.boundary_start - i.boundary_offset;
    let b = num2 - num3 - depth / 2.0 - 60.0;
    let d = (i.terrain_size_x / 2.0 + i.island_distance).min(b) + offset;
    let size = v3(num2 * 2.0, height, depth);
    let center = match direction {
        1 => v3(0.0, 0.0, d),
        3 => v3(0.0, 0.0, -d),
        2 => v3(d, 0.0, 0.0),
        4 => v3(-d, 0.0, 0.0),
        _ => return None,
    };
    Some((center, size))
}

/// port: DeepSeaManager.ResetTimeToNextOpening — `Random.Range(min, max(min, max))` (`range`).
#[crate::probe::hit]
pub fn reset_time_to_next_opening(world: &mut World, e: Entity, cooldown_min: f32, cooldown_max: f32, range: impl FnOnce(f32, f32) -> f32) {
    let v = range(cooldown_min, cooldown_min.max(cooldown_max));
    crate::deep_sea_sync::set_time_to_next_opening(world, e, v);
}

/// port: DeepSeaManager.FillVehicleWhitelist — each non-null prefab's id, in list order.
#[crate::probe::hit]
pub fn fill_vehicle_whitelist(whitelist: &[Option<u32>], out: &mut Vec<u32>) {
    for id in whitelist.iter().flatten() {
        if !out.contains(id) {
            out.push(*id);
        }
    }
}

/// port: DeepSeaPortal.Save — `deepSeaPortal{triggerSize: localScale, portalMode}`.
#[crate::probe::hit]
pub fn portal_save(local_scale: Vec3, portal_mode: i32, msg: &mut ProtoEntity) {
    let trigger_size = Vector3 { x: local_scale.x, y: local_scale.y, z: local_scale.z };
    msg.deep_sea_portal = Some(Box::new(ProtoPortal { trigger_size, portal_mode }));
}
