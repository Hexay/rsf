//! RoomOcclusionManager's always-on part: the portal state counter. The partition itself runs only
//! with `room.occlusion` > 0 (default 0).

use bevy_ecs::prelude::*;

use crate::probe::{V, inventory};

/// `RoomOcclusionManager.PortalStateVersion`; inserted at boot (`sim`): a resource added mid-run
/// reorders queries (resources are entities).
#[derive(Resource, Default)]
pub struct PortalStateVersion(pub i32);

/// port: RoomOcclusionManager.OnPortalStateChanged — the version bump.
#[crate::probe::hit]
pub fn on_portal_state_changed(world: &mut World, portal: Entity, opened: bool) {
    world.get_resource_or_init::<PortalStateVersion>().0 += 1;
    // TODO: OnPortalOpened(portal) repartitions; only with an active partition (room.occlusion > 0)
    let _ = (portal, opened);
}

inventory::submit! {
    crate::watch::Static {
        path: "RoomOcclusionManager.PortalStateVersion",
        read: |w| V::Int(w.get_resource::<PortalStateVersion>().map_or(0, |v| v.0).into()),
        set: Some(|w, v| {
            let n = v.as_i64().ok_or_else(|| format!("not an int: {v}"))?;
            w.get_resource_or_init::<PortalStateVersion>().0 = n as i32;
            Ok(())
        }),
    }
}
