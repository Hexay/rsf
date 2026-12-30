//! Unity's Rigidbody enums as PhysX's flags.

use bevy_ecs::prelude::*;
use rsf_physx::body_flag;

/// `CollisionDetectionMode` → body flags: Continuous and ContinuousDynamic CCD, ContinuousSpeculative speculative CCD,
/// Discrete none.
pub fn ccd_flags(mode: u32) -> u32 {
    match mode {
        1 => body_flag::ENABLE_CCD | body_flag::CCD_STATICS_ONLY,
        2 => body_flag::ENABLE_CCD,
        3 => body_flag::ENABLE_SPECULATIVE_CCD,
        _ => 0,
    }
}

/// [`ccd_flags`] of the Rigidbody at `path` in `prefab` (components.json), as authored: no script changes a vehicle's
/// but while it is kinematic.
pub fn authored_ccd(world: &World, prefab: u32, path: &str) -> u32 {
    let info = world.resource::<crate::truth::Prefabs>().get(prefab);
    let body = info.and_then(|i| i.components.rigidbodies.iter().find(|b| b.path == path));
    body.and_then(|b| b.collision_mode()).map_or(0, ccd_flags)
}

/// `RigidbodyConstraints`' FreezePosition X/Y/Z (2/4/8) as PhysX's linear lock flags (1/2/4).
/// TODO(exact): taken as the lock flags; no vanilla body with a frozen position was read
pub fn lock_flags(constraints: u32) -> u8 {
    ((constraints >> 1) & 7) as u8
}

/// `RigidbodyConstraints`' FreezeRotation X/Y/Z (16/32/64) as `rsf_physx::Body::frozen`.
pub fn frozen_axes(constraints: u32) -> u32 {
    (constraints >> 4) & 7
}
