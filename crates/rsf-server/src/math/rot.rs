//! Unity rotation helpers the server's spawn code needs: `Quaternion.LookRotation`,
//! `QuaternionEx.LookRotationForcedUp/Normal` and `Quaternion.eulerAngles` (f32, not bit-exact).

use rsf_physics::{Quat, Vec3, quat, v3};

fn normalize(v: Vec3) -> Vec3 {
    v.normalize_or_zero()
}

/// `Quaternion.LookRotation(forward, up)`: +Z along `forward`, +Y as close to `up` as allowed.
pub fn look_rotation(forward: Vec3, up: Vec3) -> Quat {
    let z = normalize(forward);
    if z == Vec3::ZERO {
        return Quat::IDENTITY;
    }
    let mut x = normalize(up.cross(z));
    if x == Vec3::ZERO {
        x = normalize(v3(0.0, 0.0, 1.0).cross(z));
    }
    let y = z.cross(x);
    let (m00, m01, m02) = (x.x, y.x, z.x);
    let (m10, m11, m12) = (x.y, y.y, z.y);
    let (m20, m21, m22) = (x.z, y.z, z.z);
    let trace = m00 + m11 + m22;
    if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        quat((m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s)
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        quat(0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s)
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        quat((m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s)
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        quat((m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s)
    }
}

/// port: QuaternionEx.LookRotationForcedUp
pub fn look_rotation_forced_up(forward: Vec3, up: Vec3) -> Quat {
    if forward == up {
        return look_rotation(up, Vec3::UP);
    }
    let rhs = forward.cross(up);
    look_rotation(up.cross(rhs), up)
}

/// port: QuaternionEx.LookRotationNormal (no `up`)
pub fn look_rotation_normal(normal: Vec3) -> Quat {
    let down = v3(0.0, -1.0, 0.0);
    if normal == Vec3::UP {
        return look_rotation_forced_up(v3(0.0, 0.0, 1.0), normal);
    }
    if normal == down {
        return look_rotation_forced_up(v3(0.0, 0.0, -1.0), normal);
    }
    if normal.y == 0.0 {
        return look_rotation_forced_up(Vec3::UP, normal);
    }
    let rhs = normal.cross(Vec3::UP);
    look_rotation_forced_up(-normal.cross(rhs), normal)
}

/// `Quaternion.eulerAngles` (Unity's ZXY order), degrees in [0, 360).
pub fn euler_angles(q: Quat) -> Vec3 {
    let sinx = (2.0 * (q.w * q.x - q.y * q.z)).clamp(-1.0, 1.0);
    let x = sinx.asin();
    let y = (2.0 * (q.w * q.y + q.x * q.z)).atan2(1.0 - 2.0 * (q.x * q.x + q.y * q.y));
    let z = (2.0 * (q.w * q.z + q.x * q.y)).atan2(1.0 - 2.0 * (q.x * q.x + q.z * q.z));
    let wrap = |a: f32| a.to_degrees().rem_euclid(360.0);
    v3(wrap(x), wrap(y), wrap(z))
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
