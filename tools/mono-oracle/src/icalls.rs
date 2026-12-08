//! UnityEngine internal calls the oracle's managed code reaches, routed to rsf-unity's ports (the
//! same split as rsre emit's binding layer: managed code is vanilla's own, the engine is ours).
//! An icall not listed here throws `MissingMethodException`, reported as a vanilla error.

use std::ffi::c_void;

use rsf_physics::v3;
use rsf_unity::unity;

use crate::mono::Mono;

type V3 = [f32; 3];
type Q4 = [f32; 4];

/// `Quaternion.Internal_LookRotation_Injected(in Vector3, in Vector3, out Quaternion)`.
extern "C" fn look_rotation(forward: *const V3, up: *const V3, ret: *mut Q4) {
    // SAFETY: Mono passes the managed in/out slots by pointer.
    let (f, u) = unsafe { (*forward, *up) };
    let q = unity::look_rotation(v3(f[0], f[1], f[2]), v3(u[0], u[1], u[2]));
    // SAFETY: as above.
    unsafe { *ret = [q.x, q.y, q.z, q.w] };
}

/// `Quaternion.Internal_ToEulerRad_Injected(in Quaternion, out Vector3)`.
extern "C" fn to_euler_rad(q: *const Q4, ret: *mut V3) {
    // SAFETY: as look_rotation.
    let q = unsafe { *q };
    let e = unity::to_euler_rad(rsf_physics::quat(q[0], q[1], q[2], q[3]));
    // SAFETY: as look_rotation.
    unsafe { *ret = [e.x, e.y, e.z] };
}

/// `ManagedSpanWrapper`: a pinned UTF-16 span.
#[repr(C)]
struct Span {
    begin: *const u16,
    length: i32,
}

/// `Animator.StringToHash_Injected(ref ManagedSpanWrapper)`: CRC-32 (IEEE) of the UTF-8 name
/// (rsf-server animal/brain/env.rs `anim_hash`, which this crate can't depend on).
extern "C" fn string_to_hash(name: *const Span) -> i32 {
    // SAFETY: Mono passes the ref struct by pointer; the span is pinned for the call.
    let units = unsafe {
        let s = &*name;
        if s.begin.is_null() || s.length <= 0 { &[][..] } else { std::slice::from_raw_parts(s.begin, s.length as usize) }
    };
    let mut c = !0u32;
    for b in String::from_utf16_lossy(units).bytes() {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c as i32
}

pub const ROUTED: &[&str] = &[
    "UnityEngine.Quaternion::Internal_LookRotation_Injected",
    "UnityEngine.Quaternion::Internal_ToEulerRad_Injected",
    "UnityEngine.Animator::StringToHash_Injected",
];

pub fn install(mono: &Mono) {
    let fns: [*const c_void; 3] =
        [look_rotation as *const c_void, to_euler_rad as *const c_void, string_to_hash as *const c_void];
    for (name, f) in ROUTED.iter().zip(fns) {
        mono.icall(name, f);
    }
}
