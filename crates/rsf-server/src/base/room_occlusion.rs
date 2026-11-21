//! RoomOcclusionManager's always-on part: the portal state counter. The partition itself runs only
//! with `room.occlusion` > 0 (default 0).

use bevy_ecs::prelude::*;

use crate::building::BuildingManager;
use crate::probe::{V, inventory};

/// port: RoomOcclusionManager.OnPortalStateChanged — the version bump.
#[crate::probe::hit]
pub fn on_portal_state_changed(world: &mut World, portal: Entity, opened: bool) {
    world.get_resource_or_init::<BuildingManager>().portal_state_version += 1;
    // TODO: OnPortalOpened(portal) repartitions; only with an active partition (room.occlusion > 0)
    let _ = (portal, opened);
}

// Constant: vanilla only subscribes with an active partition.
inventory::submit! {
    crate::watch::Static { path: "RoomOcclusionManager.subscribed", read: |_| V::Bool(false), set: None }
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
