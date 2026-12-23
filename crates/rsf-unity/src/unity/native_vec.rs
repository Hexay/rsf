//! UnityPlayer.so's native `Vector3` internal calls, transcribed from build 26139947's Linux player
//! (`Vector3::Internal_RotateTowards_Injected` → `RotateTowards`, `Matrix3x3f::SetAxisAngle`):
//! per-op f32, glibc `sqrtf`/`acosf`/`sinf`/`cosf`. The slerp family is in `rsf_physics::math::slerp`.
// the player's `ucomiss` branches: NaN takes the `!(a > b)` side
#![allow(clippy::neg_cmp_op_on_partial_ord)]

pub use rsf_physics::math::slerp::lerp_native;
use rsf_physics::math::slerp::{EPSILON, div, ortho_normal, rotate_axis_angle, slerp, slerp_unclamped};
use rsf_physics::{Vec3, v3};

/// `MoveTowards`: the step is the unit delta times `max`; a tiny delta stays at `from`.
fn move_towards(from: Vec3, to: Vec3, max: f32) -> Vec3 {
    let d = to - from;
    let sq = d.length_squared();
    if !(sq > max * max) {
        return to;
    }
    let len = sq.sqrt();
    if !(len > EPSILON) {
        return from;
    }
    let u = div(d, len);
    v3(from.x + u.x * max, from.y + u.y * max, from.z + u.z * max)
}

/// port: Vector3.SlerpUnclamped
#[cover]
pub fn slerp_unclamped_v(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    slerp_unclamped(a, b, t)
}

/// port: Vector3.Slerp — the icall clamps `t` (`t < 0 ? 0 : min(1, t)`, NaN kept).
#[cover]
pub fn slerp_v(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    slerp(a, b, t)
}

/// port: Vector3.RotateTowards (native; the opposite-direction branch is Unity's reference source,
/// not checked against the disassembly)
#[cover]
pub fn rotate_towards(from: Vec3, to: Vec3, max_rad: f32, max_mag: f32) -> Vec3 {
    let (lm, rm) = (from.length(), to.length());
    if !(lm > EPSILON && rm > EPSILON) {
        return move_towards(from, to, max_mag);
    }
    let (ln, rn) = (div(from, lm), div(to, rm));
    let d = ln.dot(rn);
    if d > 1.0 - EPSILON {
        return move_towards(from, to, max_mag);
    }
    let r = if d < -1.0 + EPSILON {
        rotate_axis_angle(ortho_normal(ln), max_rad, ln)
    } else {
        let angle = d.acos();
        let c = ln.cross(rn);
        let axis = div(c, c.length());
        rotate_axis_angle(axis, if angle < max_rad { angle } else { max_rad }, ln)
    };
    let delta = rm - lm;
    let m = if delta > 0.0 { lm + if max_mag < delta { max_mag } else { delta } } else { lm - if max_mag < -delta { max_mag } else { -delta } };
    r * m
}
