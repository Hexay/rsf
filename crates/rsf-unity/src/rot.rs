//! Unity rotation helpers the server's spawn code needs: `Quaternion.LookRotation`,
//! `QuaternionEx.LookRotationForcedUp/Normal` and `Quaternion.eulerAngles` (bit-exact: `unity`).

use rsf_physics::{Quat, Vec3, v3};

use super::unity::{cross_v, eq_v, normalized_v};

pub fn normalize(v: Vec3) -> Vec3 {
    v.normalize_or_zero()
}

/// `Quaternion.LookRotation(forward, up)`: +Z along `forward`, +Y as close to `up` as allowed.
pub fn look_rotation(forward: Vec3, up: Vec3) -> Quat {
    super::unity::look_rotation(forward, up)
}

/// port: QuaternionEx.LookRotationForcedUp
#[cover]
pub fn look_rotation_forced_up(forward: Vec3, up: Vec3) -> Quat {
    if eq_v(forward, up) {
        return look_rotation(up, Vec3::UP);
    }
    let rhs = cross_v(forward, up);
    look_rotation(cross_v(up, rhs), up)
}

/// port: QuaternionEx.LookRotationNormal (no `up`)
#[cover]
pub fn look_rotation_normal(normal: Vec3) -> Quat {
    if eq_v(normal, Vec3::UP) {
        return look_rotation_forced_up(v3(0.0, 0.0, 1.0), normal);
    }
    if eq_v(normal, v3(0.0, -1.0, 0.0)) {
        return look_rotation_forced_up(v3(0.0, 0.0, -1.0), normal);
    }
    if normal.y == 0.0 {
        return look_rotation_forced_up(Vec3::UP, normal);
    }
    let rhs = cross_v(normal, Vec3::UP);
    look_rotation_forced_up(-cross_v(normal, rhs), normal)
}

/// `Quaternion.eulerAngles` (Unity's ZXY order), degrees in [−0.0057, 360.0057).
pub fn euler_angles(q: Quat) -> Vec3 {
    super::unity::euler_angles(q)
}

/// port: Vector3Ex.Direction2D — `(aimAt − aimFrom)` flattened, `.normalized` (managed).
#[cover]
pub fn direction_2d(aim_at: Vec3, aim_from: Vec3) -> Vec3 {
    normalized_v(v3(aim_at.x - aim_from.x, 0.0, aim_at.z - aim_from.z))
}
