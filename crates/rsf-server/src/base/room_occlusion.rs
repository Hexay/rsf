//! RoomOcclusionManager's always-on part: the portal state counter. The partition itself runs only
//! with `room.occlusion` > 0 (default 0).

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;

use crate::building::BuildingManager;
use crate::probe::{V, inventory};

/// port: RoomOcclusionManager.OnPortalStateChanged — the version bump.
#[crate::probe::hit]
pub fn on_portal_state_changed(world: &mut World, portal: Entity, opened: bool) {
    world.get_resource_or_init::<BuildingManager>().portal_state_version += 1;
    // TODO: OnPortalOpened(portal) repartitions; only with an active partition (room.occlusion > 0)
    let _ = (portal, opened);
}

/// `RoomOcclusionManager.subscribed`: vanilla subscribes only with an active partition.
const SUBSCRIBED: bool = false;

/// port: RoomOcclusionManager.OnEntitySpawned (BaseEntity.ServerInit's, on `Networkable` insert).
#[crate::probe::hit]
pub fn on_entity_spawned(world: &mut DeferredWorld, e: Entity) {
    on_filler_changed(world, e);
}

/// port: RoomOcclusionManager.OnFillerChanged — a vision-blocking filler dirties the portals.
/// TODO: `RoomEntityBridge.IsVisionBlockingFiller` (RoomVisionBlocker) and `portalsDirty`, with a partition.
#[crate::probe::hit]
fn on_filler_changed(world: &mut DeferredWorld, _filler: Entity) {
    if SUBSCRIBED && let Some(mut m) = world.get_resource_mut::<BuildingManager>() {
        m.portal_state_version += 1;
    }
}

inventory::submit! {
    crate::watch::Static { path: "RoomOcclusionManager.subscribed", read: |_| V::Bool(SUBSCRIBED), set: None }
}

inventory::submit! {
    crate::watch::Static {
        path: "RoomOcclusionManager.PortalStateVersion",
        read: |w| V::Int(w.get_resource::<BuildingManager>().map_or(0, |m| m.portal_state_version).into()),
        set: Some(|w, v| {
            let n = v.as_i64().ok_or_else(|| format!("not an int: {v}"))?;
            w.get_resource_or_init::<BuildingManager>().portal_state_version = n as i32;
            Ok(())
        }),
    }
}
