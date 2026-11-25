//! Interop spike exports: call overhead, batched struct transfer, panic containment and
//! per-load static isolation. See `docs/archive/spike/INTEROP-SPIKE.md`.

use std::sync::atomic::{AtomicU32, Ordering};

use crate::guard;

/// Layout mirrored by `EntityPos` in `bridge/src/Native.cs`; change both together.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct EntityPos {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub flags: u32,
}

static LOAD_COUNTER: AtomicU32 = AtomicU32::new(0);

#[unsafe(no_mangle)]
pub extern "C" fn rsf_add(a: i32, b: i32) -> i32 {
    a.wrapping_add(b)
}

/// Returns the sum of x+y+z over `len` entries, or NaN if `ptr` is null.
///
/// # Safety
/// `ptr` must point to `len` initialised `EntityPos` values that stay pinned for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsf_sum_positions(ptr: *const EntityPos, len: usize) -> f64 {
    if ptr.is_null() {
        return f64::NAN;
    }
    // SAFETY: caller contract above; the bridge passes a `fixed`-pinned array and its length.
    let items = unsafe { std::slice::from_raw_parts(ptr, len) };
    guard(f64::NAN, || items.iter().map(|e| f64::from(e.x + e.y + e.z)).sum())
}

/// Panics inside the guard; returns -1 when the panic was contained.
#[unsafe(no_mangle)]
pub extern "C" fn rsf_panic_probe() -> i32 {
    guard(-1, || panic!("rsf_panic_probe: deliberate panic"))
}

/// Increments a static and returns the new value. A freshly loaded copy of the library starts
/// at 1, which is how the bridge proves shadow copies are independent instances.
#[unsafe(no_mangle)]
pub extern "C" fn rsf_bump_counter() -> u32 {
    LOAD_COUNTER.fetch_add(1, Ordering::Relaxed) + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sum_positions_adds_components() {
        let items = [
            EntityPos { x: 1.0, y: 2.0, z: 3.0, ..Default::default() },
            EntityPos { x: 0.5, y: 0.5, z: 0.0, ..Default::default() },
        ];
        // SAFETY: pointer and length come from a live local array.
        let sum = unsafe { rsf_sum_positions(items.as_ptr(), items.len()) };
        assert!((sum - 7.0).abs() < f64::EPSILON);
    }

    #[test]
    fn sum_positions_rejects_null() {
        // SAFETY: null is the documented rejection path.
        assert!(unsafe { rsf_sum_positions(std::ptr::null(), 4) }.is_nan());
    }

    #[test]
    fn panic_is_contained() {
        assert_eq!(rsf_panic_probe(), -1);
    }

    #[test]
    fn entity_pos_layout_matches_bridge() {
        assert_eq!(size_of::<EntityPos>(), 24);
        assert_eq!(align_of::<EntityPos>(), 8);
    }
}
