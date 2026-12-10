//! Transform hierarchy stubs: each Transform's fake pointer keys a local pose, parent and children;
//! the world-space icalls run rsf-unity's chain math (`rsf_unity::unity::transform`), so the oracle
//! checks managed code above Transform, not Transform itself. [inferred] marks math that has no
//! rsf-unity port: SetParent(worldPositionStays) and lossyScale (per-axis product, no skew).

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use rsf_physics::math::unity::rotate_native;
use rsf_physics::{Quat, Vec3, quat, v3};
use rsf_unity::unity::transform::{self as tr, Local};

use crate::engine::{handle_of, with_mono};
use crate::mono::{Mono, P};

struct Node {
    local: Local,
    parent: Option<u64>,
    children: Vec<u64>,
}

thread_local! {
    static TREE: RefCell<HashMap<u64, Node>> = RefCell::new(HashMap::new());
}

const ROOT: Local = Local { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE };

pub fn reset() {
    TREE.with(|t| t.borrow_mut().clear());
}

fn with<R>(f: impl FnOnce(&mut HashMap<u64, Node>) -> R) -> R {
    TREE.with(|t| f(&mut t.borrow_mut()))
}

fn node(t: &mut HashMap<u64, Node>, id: u64) -> &mut Node {
    t.entry(id).or_insert(Node { local: ROOT, parent: None, children: Vec::new() })
}

fn parent_of(t: &HashMap<u64, Node>, id: u64) -> Option<u64> {
    t.get(&id).and_then(|n| n.parent)
}

/// Root-first local poses from the root down to `id`.
fn chain(t: &HashMap<u64, Node>, id: u64) -> Vec<Local> {
    let mut c = Vec::new();
    let mut at = Some(id);
    while let Some(i) = at {
        c.push(t.get(&i).map_or(ROOT, |n| n.local));
        at = parent_of(t, i);
    }
    c.reverse();
    c
}

fn parent_chain(t: &HashMap<u64, Node>, id: u64) -> Vec<Local> {
    parent_of(t, id).map_or_else(Vec::new, |p| chain(t, p))
}

fn is_child_of(t: &HashMap<u64, Node>, id: u64, of: u64) -> bool {
    let mut at = Some(id);
    while let Some(i) = at {
        if i == of {
            return true;
        }
        at = parent_of(t, i);
    }
    false
}

fn lossy(c: &[Local]) -> Vec3 {
    c.iter().fold(Vec3::ONE, |s, n| s.mul_elem(n.scale))
}

fn inverse_vector(c: &[Local], v: Vec3) -> Vec3 {
    c.iter().fold(v, |v, n| {
        let r = rotate_native(n.rotation.conjugate(), v);
        v3(r.x / n.scale.x, r.y / n.scale.y, r.z / n.scale.z)
    })
}

fn vector(c: &[Local], v: Vec3) -> Vec3 {
    c.iter().rev().fold(v, |v, n| rotate_native(n.rotation, v.mul_elem(n.scale)))
}

fn set_world_position(t: &mut HashMap<u64, Node>, id: u64, p: Vec3) {
    let pc = parent_chain(t, id);
    node(t, id).local.position = if pc.is_empty() { p } else { tr::inverse_transform_point(&pc, p) };
}

fn set_world_rotation(t: &mut HashMap<u64, Node>, id: u64, q: Quat) {
    let c = chain(t, id);
    node(t, id).local.rotation = tr::local_for_world(&c, q);
}

// Marshalling: Unity passes Vector3/Quaternion by pointer as plain floats.
unsafe fn rd3(p: *const [f32; 3]) -> Vec3 {
    // SAFETY: caller passes a managed Vector3.
    let a = unsafe { *p };
    v3(a[0], a[1], a[2])
}
unsafe fn wr3(p: *mut [f32; 3], v: Vec3) {
    // SAFETY: caller passes a managed `out Vector3`.
    unsafe { *p = [v.x, v.y, v.z] };
}
unsafe fn rdq(p: *const [f32; 4]) -> Quat {
    // SAFETY: caller passes a managed Quaternion.
    let a = unsafe { *p };
    quat(a[0], a[1], a[2], a[3])
}
unsafe fn wrq(p: *mut [f32; 4], q: Quat) {
    // SAFETY: caller passes a managed `out Quaternion`.
    unsafe { *p = [q.x, q.y, q.z, q.w] };
}

macro_rules! get3 {
    ($name:ident, |$t:ident, $id:ident| $e:expr) => {
        extern "C" fn $name(this: P, out: *mut [f32; 3]) {
            let v = with(|$t| {
                let $id = this as u64;
                $e
            });
            // SAFETY: see wr3.
            unsafe { wr3(out, v) };
        }
    };
}
macro_rules! map3 {
    ($name:ident, |$c:ident, $v:ident| $e:expr) => {
        extern "C" fn $name(this: P, input: *const [f32; 3], out: *mut [f32; 3]) {
            // SAFETY: see rd3.
            let $v = unsafe { rd3(input) };
            let r = with(|t| {
                let $c = chain(t, this as u64);
                $e
            });
            // SAFETY: see wr3.
            unsafe { wr3(out, r) };
        }
    };
}

get3!(get_position, |t, id| tr::world_position(&chain(t, id)));
get3!(get_local_position, |t, id| node(t, id).local.position);
get3!(get_local_scale, |t, id| node(t, id).local.scale);
get3!(get_lossy_scale, |t, id| lossy(&chain(t, id)));
map3!(transform_point, |c, v| tr::transform_point(&c, v));
map3!(transform_direction, |c, v| tr::transform_direction(&c, v));
map3!(transform_vector, |c, v| vector(&c, v));
map3!(inverse_transform_point, |c, v| tr::inverse_transform_point(&c, v));
map3!(inverse_transform_direction, |c, v| tr::inverse_transform_direction(&c, v));
map3!(inverse_transform_vector, |c, v| inverse_vector(&c, v));

extern "C" fn set_position(this: P, v: *const [f32; 3]) {
    // SAFETY: see rd3.
    let p = unsafe { rd3(v) };
    with(|t| set_world_position(t, this as u64, p));
}
extern "C" fn set_local_position(this: P, v: *const [f32; 3]) {
    // SAFETY: see rd3.
    let p = unsafe { rd3(v) };
    with(|t| node(t, this as u64).local.position = p);
}
extern "C" fn set_local_scale(this: P, v: *const [f32; 3]) {
    // SAFETY: see rd3.
    let s = unsafe { rd3(v) };
    with(|t| node(t, this as u64).local.scale = s);
}
extern "C" fn get_rotation(this: P, out: *mut [f32; 4]) {
    let q = with(|t| tr::world_rotation(&chain(t, this as u64)));
    // SAFETY: see wrq.
    unsafe { wrq(out, q) };
}
extern "C" fn get_local_rotation(this: P, out: *mut [f32; 4]) {
    let q = with(|t| node(t, this as u64).local.rotation);
    // SAFETY: see wrq.
    unsafe { wrq(out, q) };
}
extern "C" fn set_rotation(this: P, v: *const [f32; 4]) {
    // SAFETY: see rdq.
    let q = unsafe { rdq(v) };
    with(|t| set_world_rotation(t, this as u64, q));
}
extern "C" fn set_local_rotation(this: P, v: *const [f32; 4]) {
    // SAFETY: see rdq.
    let q = unsafe { rdq(v) };
    with(|t| node(t, this as u64).local.rotation = tr::store(q));
}
extern "C" fn set_position_and_rotation(this: P, p: *const [f32; 3], q: *const [f32; 4]) {
    set_position(this, p);
    set_rotation(this, q);
}
extern "C" fn set_local_position_and_rotation(this: P, p: *const [f32; 3], q: *const [f32; 4]) {
    set_local_position(this, p);
    set_local_rotation(this, q);
}
extern "C" fn get_position_and_rotation(this: P, p: *mut [f32; 3], q: *mut [f32; 4]) {
    get_position(this, p);
    get_rotation(this, q);
}
extern "C" fn get_local_position_and_rotation(this: P, p: *mut [f32; 3], q: *mut [f32; 4]) {
    get_local_position(this, p);
    get_local_rotation(this, q);
}

fn handle(fake: Option<u64>) -> P {
    fake.and_then(|f| with_mono(|m| handle_of(m, f))).unwrap_or(std::ptr::null_mut())
}
extern "C" fn get_parent(this: P) -> P {
    handle(with(|t| parent_of(t, this as u64)))
}
extern "C" fn get_root(this: P) -> P {
    handle(Some(with(|t| chain_root(t, this as u64))))
}
fn chain_root(t: &HashMap<u64, Node>, mut id: u64) -> u64 {
    while let Some(p) = parent_of(t, id) {
        id = p;
    }
    id
}
extern "C" fn child_count(this: P) -> i32 {
    with(|t| t.get(&(this as u64)).map_or(0, |n| n.children.len() as i32))
}
extern "C" fn get_child(this: P, i: i32) -> P {
    handle(with(|t| t.get(&(this as u64)).and_then(|n| n.children.get(usize::try_from(i).ok()?).copied())))
}
extern "C" fn is_child_of_icall(this: P, of: P) -> u8 {
    u8::from(!of.is_null() && with(|t| is_child_of(t, this as u64, of as u64)))
}

/// Unity refuses a parent inside the node's own subtree; [inferred] world pose kept by inverting
/// the new parent chain, scale divided by its lossy scale.
extern "C" fn set_parent(this: P, parent: P, stays: u8) {
    let (id, p) = (this as u64, (!parent.is_null()).then_some(parent as u64));
    with(|t| {
        if p.is_some_and(|p| is_child_of(t, p, id)) {
            return;
        }
        let c = chain(t, id);
        let (wp, wq, ws) = (tr::world_position(&c), tr::world_rotation(&c), lossy(&c));
        if let Some(old) = parent_of(t, id) {
            node(t, old).children.retain(|&k| k != id);
        }
        node(t, id).parent = p;
        if let Some(p) = p {
            node(t, p).children.push(id);
        }
        if stays != 0 {
            let pc = parent_chain(t, id);
            let ps = lossy(&pc);
            set_world_position(t, id, wp);
            set_world_rotation(t, id, wq);
            node(t, id).local.scale = v3(ws.x / ps.x, ws.y / ps.y, ws.z / ps.z);
        }
    });
}

pub fn install(m: &Mono) {
    let routes: &[(&str, *const c_void)] = &[
        ("get_position_Injected", get_position as *const _),
        ("set_position_Injected", set_position as *const _),
        ("get_localPosition_Injected", get_local_position as *const _),
        ("set_localPosition_Injected", set_local_position as *const _),
        ("get_rotation_Injected", get_rotation as *const _),
        ("set_rotation_Injected", set_rotation as *const _),
        ("get_localRotation_Injected", get_local_rotation as *const _),
        ("set_localRotation_Injected", set_local_rotation as *const _),
        ("get_localScale_Injected", get_local_scale as *const _),
        ("set_localScale_Injected", set_local_scale as *const _),
        ("get_lossyScale_Injected", get_lossy_scale as *const _),
        ("SetPositionAndRotation_Injected", set_position_and_rotation as *const _),
        ("SetLocalPositionAndRotation_Injected", set_local_position_and_rotation as *const _),
        ("GetPositionAndRotation_Injected", get_position_and_rotation as *const _),
        ("GetLocalPositionAndRotation_Injected", get_local_position_and_rotation as *const _),
        ("TransformPoint_Injected", transform_point as *const _),
        ("TransformDirection_Injected", transform_direction as *const _),
        ("TransformVector_Injected", transform_vector as *const _),
        ("InverseTransformPoint_Injected", inverse_transform_point as *const _),
        ("InverseTransformDirection_Injected", inverse_transform_direction as *const _),
        ("InverseTransformVector_Injected", inverse_transform_vector as *const _),
        ("GetParent_Injected", get_parent as *const _),
        ("SetParent_Injected", set_parent as *const _),
        ("GetRoot_Injected", get_root as *const _),
        ("get_childCount_Injected", child_count as *const _),
        ("GetChildCount_Injected", child_count as *const _),
        ("GetChild_Injected", get_child as *const _),
        ("IsChildOf_Injected", is_child_of_icall as *const _),
    ];
    for (n, f) in routes {
        m.icall(&format!("UnityEngine.Transform::{n}"), *f);
    }
}
