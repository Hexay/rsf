//! Physics and navmesh queries (`HostApi.physics`, `HostApi.nav_sample`): `Physics.*` /
//! `PhysicsScene.*` and `NavMesh.SamplePosition` of the stand-in (Standin/Impl/Physics.cs) answered
//! from the server's world.

use crate::abi::guarded;
use crate::world::read_view;

/// What a [`PhysicsQuery`] asks (Standin/Impl/Physics.cs uses the same numbers).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicsKind {
    /// `Raycast`: `origin`, `dir`, `max`.
    Ray = 0,
    /// `SphereCast`: as a ray, plus `radius`.
    SphereCast = 1,
    /// `OverlapSphere` / `CheckSphere`: `origin` = centre, `radius`.
    Sphere = 2,
    /// `OverlapCapsule` / `CheckCapsule`: `origin` and `dir` = the two points, `radius`.
    Capsule = 3,
    /// `OverlapBox` / `CheckBox`: `origin` = centre, `dir` = half extents, `rot`.
    Box = 4,
}

impl PhysicsKind {
    pub fn from_u8(v: u8) -> Option<Self> {
        [Self::Ray, Self::SphereCast, Self::Sphere, Self::Capsule, Self::Box].get(v as usize).copied()
    }

    pub fn is_cast(self) -> bool {
        matches!(self, Self::Ray | Self::SphereCast)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PhysicsQuery {
    pub kind: u8,
    /// Casts: 1 = one hit per collider (`*All`, `*NonAlloc`), 0 = the nearest. Overlaps: 0 = stop
    /// at the first (`Check*`).
    pub all: u8,
    pub mask: i32,
    pub origin: [f32; 3],
    pub dir: [f32; 3],
    /// x, y, z, w.
    pub rot: [f32; 4],
    pub radius: f32,
    pub max: f32,
}

/// Which collider a [`PhysicsHit`] is (`PhysicsHit::id` names it within the kind).
pub const COLLIDER_TERRAIN: u8 = 0;
/// A map prefab's collider: `id` = its index in the static set.
pub const COLLIDER_STATIC: u8 = 1;
/// An entity's collider: `id` = its net id.
pub const COLLIDER_ENTITY: u8 = 2;
pub const COLLIDER_WATER: u8 = 3;

/// A cast's `RaycastHit`, or an overlap's collider (only `collider`/`id`/`layer` set).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PhysicsHit {
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub distance: f32,
    /// `RaycastHit.triangleIndex`; -1 = none.
    pub triangle: i32,
    pub layer: i32,
    pub collider: u8,
    pub id: u64,
}

/// `NavMeshHit`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NavHit {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub distance: f32,
    pub mask: i32,
}

pub(crate) extern "C" fn physics(q: *const PhysicsQuery, out: *mut PhysicsHit, cap: usize) -> usize {
    if q.is_null() {
        return 0;
    }
    // SAFETY: the managed side passes one query for the call.
    let q = unsafe { *q };
    let mut all = Vec::new();
    guarded(|| {
        read_view(|v| v.physics(&q, &mut all));
    });
    if !out.is_null() {
        // SAFETY: the managed side passes a buffer of `cap` hits.
        let buf = unsafe { std::slice::from_raw_parts_mut(out, cap) };
        let n = cap.min(all.len());
        buf[..n].copy_from_slice(&all[..n]);
    }
    all.len()
}

/// `BaseNetworkable.Spawn` of a plugin's `CreateEntity` proxy: the server spawns it now (so the
/// plugin reads its net id right after); 1 = spawned, `out` = its snapshot.
pub(crate) extern "C" fn spawn(prefab_id: u32, pose: *const [f32; 6], out: *mut crate::world::EntityInfo) -> u8 {
    if pose.is_null() || out.is_null() {
        return 0;
    }
    // SAFETY: position then Euler degrees from the managed caller.
    let p = unsafe { *pose };
    let mut found = None;
    guarded(|| found = read_view(|v| v.spawn(prefab_id, [p[0], p[1], p[2]], [p[3], p[4], p[5]])).flatten());
    let Some(info) = found else { return 0 };
    // SAFETY: `out` points at one EntityInfo.
    unsafe { *out = info };
    1
}

/// 1 = a navmesh point within `max_distance` of `pos`.
pub(crate) extern "C" fn nav_sample(pos: *const [f32; 3], max_distance: f32, area_mask: i32, out: *mut NavHit) -> u8 {
    if pos.is_null() || out.is_null() {
        return 0;
    }
    // SAFETY: one position from the managed caller.
    let pos = unsafe { *pos };
    let mut found = None;
    guarded(|| found = read_view(|v| v.nav_sample(pos, max_distance, area_mask)).flatten());
    let Some(hit) = found else { return 0 };
    // SAFETY: `out` points at one NavHit.
    unsafe { *out = hit };
    1
}
