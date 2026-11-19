//! Unity rotation helpers the server's spawn code needs: `Quaternion.LookRotation`,
//! `QuaternionEx.LookRotationForcedUp/Normal` and `Quaternion.eulerAngles` (bit-exact: `math::unity`).

use rsf_physics::{Quat, Vec3, v3};

use super::unity::{cross_v, eq_v};

fn normalize(v: Vec3) -> Vec3 {
    v.normalize_or_zero()
}

/// `Quaternion.LookRotation(forward, up)`: +Z along `forward`, +Y as close to `up` as allowed.
pub fn look_rotation(forward: Vec3, up: Vec3) -> Quat {
    super::unity::look_rotation(forward, up)
}

/// port: QuaternionEx.LookRotationForcedUp
#[crate::probe::hit]
pub fn look_rotation_forced_up(forward: Vec3, up: Vec3) -> Quat {
    if eq_v(forward, up) {
        return look_rotation(up, Vec3::UP);
    }
    let rhs = cross_v(forward, up);
    look_rotation(cross_v(up, rhs), up)
}

/// port: QuaternionEx.LookRotationNormal (no `up`)
#[crate::probe::hit]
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

/// `Vector3Ex.Direction2D(from, to)`: the XZ direction, normalised.
pub fn direction_2d(from: Vec3, to: Vec3) -> Vec3 {
    normalize(v3(to.x - from.x, 0.0, to.z - from.z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsf_physics::math::unity::euler;

    #[test]
    fn euler_angles_invert_quaternion_euler() {
        for (x, y, z) in [(10.0, 20.0, 30.0), (0.0, 270.0, 0.0), (350.0, 45.0, 5.0)] {
            let e = euler_angles(euler(x, y, z));
            let back = euler(e.x, e.y, e.z).rotate(v3(0.3, 0.5, 0.7));
            let want = euler(x, y, z).rotate(v3(0.3, 0.5, 0.7));
            assert!((back - want).length() < 1e-4, "{e:?}");
        }
    }

    #[test]
    fn look_rotation_points_z_along_forward() {
        let f = normalize(v3(1.0, 0.2, -0.5));
        let q = look_rotation(f, Vec3::UP);
        assert!((q.rotate(v3(0.0, 0.0, 1.0)) - f).length() < 1e-5);
    }
}
