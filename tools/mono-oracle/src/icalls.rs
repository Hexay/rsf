//! UnityEngine internal calls the oracle's managed code reaches, routed to rsf-unity's ports (the
//! same split as rsre emit's binding layer: managed code is vanilla's own, the engine is ours).
//! An icall not listed here throws `MissingMethodException`, reported as a vanilla error.
//! Mono passes `in`/`out`/`ref` slots as pointers to the managed structs; floats by value.

use std::ffi::c_void;

use rsf_physics::{Quat, Vec3, quat, v3};
use rsf_unity::unity::{self, native_vec};

use crate::mono::Mono;

type V3 = [f32; 3];
type Q4 = [f32; 4];

fn rv(p: *const V3) -> Vec3 {
    // SAFETY: a Mono byref slot holding a Vector3.
    let a = unsafe { *p };
    v3(a[0], a[1], a[2])
}

fn rq(p: *const Q4) -> Quat {
    // SAFETY: a Mono byref slot holding a Quaternion.
    let a = unsafe { *p };
    quat(a[0], a[1], a[2], a[3])
}

fn wv(p: *mut V3, v: Vec3) {
    // SAFETY: a Mono `out Vector3` slot.
    unsafe { *p = [v.x, v.y, v.z] };
}

fn wq(p: *mut Q4, q: Quat) {
    // SAFETY: a Mono `out Quaternion` slot.
    unsafe { *p = [q.x, q.y, q.z, q.w] };
}

extern "C" fn look_rotation(f: *const V3, u: *const V3, ret: *mut Q4) {
    wq(ret, unity::look_rotation(rv(f), rv(u)));
}
extern "C" fn to_euler_rad(q: *const Q4, ret: *mut V3) {
    wv(ret, unity::to_euler_rad(rq(q)));
}
extern "C" fn from_euler_rad(e: *const V3, ret: *mut Q4) {
    wq(ret, unity::from_euler_rad(rv(e)));
}
extern "C" fn inverse(q: *const Q4, ret: *mut Q4) {
    wq(ret, unity::inverse(rq(q)));
}
extern "C" fn q_slerp(a: *const Q4, b: *const Q4, t: f32, ret: *mut Q4) {
    wq(ret, unity::slerp(rq(a), rq(b), t));
}
extern "C" fn q_slerp_unclamped(a: *const Q4, b: *const Q4, t: f32, ret: *mut Q4) {
    wq(ret, unity::slerp_unclamped(rq(a), rq(b), t));
}
extern "C" fn q_lerp(a: *const Q4, b: *const Q4, t: f32, ret: *mut Q4) {
    wq(ret, unity::lerp(rq(a), rq(b), t));
}
extern "C" fn q_lerp_unclamped(a: *const Q4, b: *const Q4, t: f32, ret: *mut Q4) {
    wq(ret, unity::lerp_unclamped(rq(a), rq(b), t));
}
extern "C" fn angle_axis(angle: f32, axis: *const V3, ret: *mut Q4) {
    wq(ret, unity::angle_axis(angle, rv(axis)));
}
extern "C" fn from_to(a: *const V3, b: *const V3, ret: *mut Q4) {
    wq(ret, unity::native::from_to_rotation_q(rv(a), rv(b)));
}
extern "C" fn v_slerp(a: *const V3, b: *const V3, t: f32, ret: *mut V3) {
    wv(ret, native_vec::slerp_v(rv(a), rv(b), t));
}
extern "C" fn v_slerp_unclamped(a: *const V3, b: *const V3, t: f32, ret: *mut V3) {
    wv(ret, native_vec::slerp_unclamped_v(rv(a), rv(b), t));
}
extern "C" fn v_rotate_towards(a: *const V3, b: *const V3, rad: f32, mag: f32, ret: *mut V3) {
    wv(ret, native_vec::rotate_towards(rv(a), rv(b), rad, mag));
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

/// `BurstCompilerService.GetOrCreateSharedMemory(ref Hash128, size, align)`: Burst's `SharedStatic` storage
/// (TerrainMeta's static ctor), zeroed on first use and the same block for the process's life per key.
extern "C" fn shared_memory(key: *const [u64; 2], size: u32, align: u32) -> *mut c_void {
    static BLOCKS: std::sync::Mutex<Vec<([u64; 2], usize)>> = std::sync::Mutex::new(Vec::new());
    // SAFETY: Mono passes the ref Hash128 by pointer.
    let k = unsafe { *key };
    let mut blocks = BLOCKS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, p)) = blocks.iter().find(|(b, _)| *b == k) {
        return *p as *mut c_void;
    }
    let Ok(layout) = std::alloc::Layout::from_size_align(size.max(1) as usize, align.max(1).next_power_of_two() as usize) else {
        return std::ptr::null_mut();
    };
    // SAFETY: a non-zero size; the block is never freed (managed code holds it as a static).
    let p = unsafe { std::alloc::alloc_zeroed(layout) };
    blocks.push((k, p as usize));
    p.cast()
}

pub fn routed() -> Vec<(&'static str, *const c_void)> {
    vec![
        ("UnityEngine.Quaternion::Internal_LookRotation_Injected", look_rotation as *const c_void),
        ("UnityEngine.Quaternion::Internal_ToEulerRad_Injected", to_euler_rad as *const c_void),
        ("UnityEngine.Quaternion::Internal_FromEulerRad_Injected", from_euler_rad as *const c_void),
        ("UnityEngine.Quaternion::Internal_Inverse_Injected", inverse as *const c_void),
        ("UnityEngine.Quaternion::Internal_Slerp_Injected", q_slerp as *const c_void),
        ("UnityEngine.Quaternion::Internal_SlerpUnclamped_Injected", q_slerp_unclamped as *const c_void),
        ("UnityEngine.Quaternion::Internal_Lerp_Injected", q_lerp as *const c_void),
        ("UnityEngine.Quaternion::Internal_LerpUnclamped_Injected", q_lerp_unclamped as *const c_void),
        ("UnityEngine.Quaternion::Internal_AngleAxis_Injected", angle_axis as *const c_void),
        ("UnityEngine.Quaternion::Internal_FromToRotation_Injected", from_to as *const c_void),
        ("UnityEngine.Vector3::Internal_Slerp_Injected", v_slerp as *const c_void),
        ("UnityEngine.Vector3::Internal_SlerpUnclamped_Injected", v_slerp_unclamped as *const c_void),
        ("UnityEngine.Vector3::Internal_RotateTowards_Injected", v_rotate_towards as *const c_void),
        ("UnityEngine.Animator::StringToHash_Injected", string_to_hash as *const c_void),
        // gotcha: Unity numbers shader properties in registration order; the ids only reach renderer calls
        ("UnityEngine.Shader::PropertyToID_Injected", string_to_hash as *const c_void),
        ("Unity.Burst.LowLevel.BurstCompilerService::GetOrCreateSharedMemory", shared_memory as *const c_void),
    ]
}

pub fn install(mono: &Mono) {
    for (name, f) in routed() {
        mono.icall(name, f);
    }
}
