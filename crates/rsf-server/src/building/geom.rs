//! The UnityEngine math placement uses, named as in C# (`Quaternion.Euler`, `Vector3.Angle`, …),
//! over rsf-physics' vector types. Native ops are f32; managed ones go through the
//! `*_managed` helpers where the width matters.

use rsf_physics::math::unity::{euler as euler_xyz, normalized_managed};
use rsf_physics::vanilla::{Bounds as PBounds, Obb};
use rsf_physics::{Quat, Vec3, v3};

use super::defs::Bounds;

/// `Quaternion.Euler(v)`.
pub fn euler(v: Vec3) -> Quat {
    euler_xyz(v.x, v.y, v.z)
}

/// `Quaternion.eulerAngles` (the native port, gimbal branch included).
pub fn euler_angles(q: Quat) -> Vec3 {
    crate::math::unity::euler_angles(q)
}

/// `Quaternion.LookRotation(forward, upwards)`.
pub fn look_rotation(forward: Vec3, up: Vec3) -> Quat {
    crate::math::rot::look_rotation(forward, up)
}

/// `Quaternion.Inverse`.
pub fn inverse(q: Quat) -> Quat {
    q.conjugate()
}

/// `Quaternion * Quaternion` (managed: each component summed wide, narrowed once).
pub fn mul(a: Quat, b: Quat) -> Quat {
    let (ax, ay, az, aw) = (a.x as f64, a.y as f64, a.z as f64, a.w as f64);
    let (bx, by, bz, bw) = (b.x as f64, b.y as f64, b.z as f64, b.w as f64);
    rsf_physics::quat(
        (aw * bx + ax * bw + ay * bz - az * by) as f32,
        (aw * by + ay * bw + az * bx - ax * bz) as f32,
        (aw * bz + az * bw + ax * by - ay * bx) as f32,
        (aw * bw - ax * bx - ay * by - az * bz) as f32,
    )
}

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

/// `Vector3.Angle` in degrees.
pub fn angle(from: Vec3, to: Vec3) -> f32 {
    let d = (from.length_squared() as f64 * to.length_squared() as f64).sqrt() as f32;
    if d < 1e-15 {
        return 0.0;
    }
    let c = (from.dot(to) / d).clamp(-1.0, 1.0);
    (c as f64).acos() as f32 * 57.29578
}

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

#[cfg(test)]
mod tests {
    use super::*;

    /// quarry-run: a quarry on a crater's snapto socket, faced along +x, saves rot (−2.5e-6, 90, 0).
    #[test]
    fn quarry_on_crater_saves_vanillas_yaw() {
        let female = rsf_physics::quat(-2.1855694e-8, 0.0, 0.0, 1.0);
        let q = mul(look_rotation(v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)), female);
        let e = euler_angles(q);
        assert_eq!((e.x, e.y, e.z), (-2.5044783e-6, 90.0, 0.0));
    }
}
