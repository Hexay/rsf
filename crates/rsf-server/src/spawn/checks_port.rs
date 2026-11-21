//! SpawnHandler.CheckBounds and the spawn point instance notifications. Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, QueryFilter, Vec3 as PVec3, v3};

use crate::math::unity::rotate;

fn scale(a: PVec3, b: PVec3) -> PVec3 {
    v3(a.x * b.x, a.y * b.y, a.z * b.z)
}

/// port: SpawnHandler.CheckBounds(GameObject,Vector3,Quaternion,Vector3,LayerMask) — `prefab`
/// None = no GameObject (true); a BaseEntity's scaled bounds box must hit nothing on `mask`.
#[crate::probe::hit]
pub fn check_bounds_mask(world: &World, prefab: Option<u32>, pos: PVec3, rot: Quat, s: PVec3, mask: i32) -> bool {
    let Some(prefab) = prefab else { return true };
    if mask != 0 {
        let bounds = world.get_resource::<crate::truth::Prefabs>().and_then(|p| p.get(prefab)).and_then(|i| i.bounds);
        if let (Some(b), Some(phys)) = (bounds, world.get_resource::<crate::physics::Physics>()) {
            let center = pos + rotate(rot, scale(b.center, s));
            if phys.world.check_box(center, scale(b.extents, s), rot, &QueryFilter::mask(mask)) {
                return false;
            }
        }
    }
    true
}

/// port: SpawnHandler.CheckBounds(GameObject,Vector3,Quaternion,Vector3) — the handler's `BoundsCheckMask`.
#[crate::probe::hit]
pub fn check_bounds(world: &World, prefab: Option<u32>, pos: PVec3, rot: Quat, s: PVec3) -> bool {
    let mask = world.get_resource::<super::SpawnHandler>().map_or(0, |h| h.settings.bounds_check_mask as i32);
    check_bounds_mask(world, prefab, pos, rot, s, mask)
}

/// A `SpawnPointInstance`'s state.
#[derive(Debug, Clone, Copy, Default)]
pub struct SpawnPointInstance {
    pub notified: bool,
    /// `parentSpawnPointUser` (the group or population) is set.
    pub has_user: bool,
    /// `parentSpawnPoint` is set.
    pub has_point: bool,
}

/// Who `Notify` / `Retire` reach: (user's `ObjectSpawned`, point's `ObjectSpawned`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Notified {
    pub user: bool,
    pub point: bool,
}

/// port: SpawnPointInstance.Notify — once: the user's then the point's `ObjectSpawned`.
#[crate::probe::hit]
pub fn notify(i: &mut SpawnPointInstance) -> Notified {
    let mut n = Notified::default();
    if !i.notified {
        n.user = i.has_user;
        n.point = i.has_point;
        i.notified = true;
    }
    n
}

/// port: SpawnPointInstance.OnDestroy — `Retire` unless the application is quitting.
#[crate::probe::hit]
pub fn on_destroy(world: &mut World, e: Entity, quitting: bool) {
    if !quitting {
        crate::spawn_group::retire(world, e);
    }
}
