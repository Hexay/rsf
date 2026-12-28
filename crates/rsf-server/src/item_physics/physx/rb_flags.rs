//! Unity's Rigidbody enums as PhysX's flags.

use rsf_physx::body_flag;

/// `CollisionDetectionMode` → body flags, as `kinds` maps theirs: ContinuousDynamic CCD,
/// ContinuousSpeculative speculative CCD, Discrete none.
pub fn ccd_flags(mode: u32) -> u32 {
    match mode {
        // TODO(exact): Continuous (1: a parachute's, its canopy's) taken as ContinuousDynamic
        1 | 2 => body_flag::ENABLE_CCD,
        3 => body_flag::ENABLE_SPECULATIVE_CCD,
        _ => 0,
    }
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
