//! rsf-unity's `Quaternion`/`Vector3` ports on glam types. Type conversion only: the maths is
//! rsf-unity's. Valid on Z-mirrored (Bevy-space) values too, since lerp and slerp commute with
//! the mirror (`convert`).

use bevy::prelude::{Quat, Vec3};
use rsf_physics::{quat, v3};
use rsf_unity::unity;

fn uq(q: Quat) -> rsf_physics::Quat {
    quat(q.x, q.y, q.z, q.w)
}

fn gq(q: rsf_physics::Quat) -> Quat {
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}

fn uv(v: Vec3) -> rsf_physics::Vec3 {
    v3(v.x, v.y, v.z)
}

fn gv(v: rsf_physics::Vec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

/// `Quaternion.Euler(x, y, z)`, degrees, Unity space.
pub fn euler(x: f32, y: f32, z: f32) -> Quat {
    gq(unity::builtins::euler3(x, y, z))
}

pub fn slerp(a: Quat, b: Quat, t: f32) -> Quat {
    gq(unity::slerp(uq(a), uq(b), t))
}

pub fn slerp_unclamped(a: Quat, b: Quat, t: f32) -> Quat {
    gq(unity::slerp_unclamped(uq(a), uq(b), t))
}

pub fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    gv(unity::lerp_v(uv(a), uv(b), t))
}

pub fn lerp_unclamped(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    gv(unity::lerp_unclamped_v(uv(a), uv(b), t))
}
