//! The UnityEngine math placement uses, named as in C# (`Quaternion.Euler`, `Vector3.Angle`, …),
//! over rsf-physics' vector types. Native ops are f32; managed ones go through the
//! `*_managed` helpers where the width matters.

use rsf_physics::math::unity::normalized_managed;
use rsf_physics::vanilla::{Bounds as PBounds, Obb};
use rsf_physics::{Quat, Vec3, v3};

use super::defs::Bounds;

pub use crate::math::unity::{euler, euler_angles, inverse, look_rotation, mul};

/// `Quaternion * Vector3` (managed).
pub fn rot(q: Quat, v: Vec3) -> Vec3 {
    rsf_physics::vanilla::rotate_managed(q, v)
}

/// `Vector3.normalized`.
pub fn normalized(v: Vec3) -> Vec3 {
    normalized_managed(v)
}

/// `Vector3.magnitude` (summed and rooted wide).
pub fn magnitude(v: Vec3) -> f32 {
    let (x, y, z) = (v.x as f64, v.y as f64, v.z as f64);
    (x * x + y * y + z * z).sqrt() as f32
}

pub fn distance(a: Vec3, b: Vec3) -> f32 {
    magnitude(a - b)
}

pub use crate::math::unity::angle_v as angle;

/// `Vector3Ex.DotDegrees`.
pub fn dot_degrees(a: Vec3, b: Vec3) -> f32 {
    let c = normalized(a).dot(normalized(b)).clamp(-1.0, 1.0);
    c.acos() * 57.29578
}

/// `Vector3.Lerp` (t clamped; managed, wide).
pub fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    let t = t.clamp(0.0, 1.0) as f64;
    let l = |a: f32, b: f32| (a as f64 + (b as f64 - a as f64) * t) as f32;
    v3(l(a.x, b.x), l(a.y, b.y), l(a.z, b.z))
}

/// `Vector3Ex.XZ3D`.
pub fn xz3d(v: Vec3) -> Vec3 {
    v3(v.x, 0.0, v.z)
}

/// `Matrix4x4.TRS(pos, rot, one).MultiplyPoint3x4(p)`.
pub fn trs_point(pos: Vec3, rot: Quat, p: Vec3) -> Vec3 {
    pos + rot.rotate(p)
}

/// `new OBB(position, rotation, bounds)`.
pub fn obb(position: Vec3, rotation: Quat, b: Bounds) -> Obb {
    Obb::new(position, Vec3::ONE, rotation, pbounds(b))
}

/// `new OBB(position, size, rotation)`: a box of `size` centred on `position`.
pub fn obb_sized(position: Vec3, size: Vec3, rotation: Quat) -> Obb {
    Obb::new(
        position,
        Vec3::ONE,
        rotation,
        PBounds::from_size(Vec3::ZERO, size),
    )
}

/// An `OBB` as an overlap volume (`GamePhysics.OverlapOBB`).
pub fn obb_volume(o: &Obb) -> rsf_physics::Volume {
    rsf_physics::Volume::Box(rsf_physics::Obb {
        center: o.position,
        rotation: o.rotation,
        half: o.extents,
    })
}

pub fn pbounds(b: Bounds) -> PBounds {
    PBounds::from_size(b.center, b.extents * 2.0)
}
