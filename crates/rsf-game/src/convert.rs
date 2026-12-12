//! Unity -> Bevy coordinates. Both are Y-up; Unity is left-handed, Bevy right-handed, so every
//! position, direction and rotation crossing the boundary is mirrored in Z here and nowhere else.
//!
//! - Positions/normals: `z -> -z`.
//! - Tangents: xyz mirrored like normals; `w` negated, because the bitangent is
//!   `cross(N, T) * w` in both engines and a mirror flips the sign of a cross product. Both
//!   engines want that bitangent along +dP/dV (mikktspace), which the test below checks.
//! - UVs: kept as Unity's. Unity stores a texture's bottom row first, at V = 0, and wgpu samples
//!   the first stored row at V = 0, so Unity UVs address the uploaded bytes directly. Flipping V
//!   would mean flipping every texture's rows, which BC6H/BC7 blocks (a sixth of Rust's
//!   textures) can't do without a re-encode; a flip here would also have to negate `w` again.
//! - Rotations: `(x, y, z, w) -> (-x, -y, z, w)` (conjugation by the Z mirror).
//! - Triangles: in both engines `cross(b - a, c - a)` of a front face points outward (Unity:
//!   clockwise in a left-handed frame; Bevy: counter-clockwise in a right-handed one). The mirror
//!   negates that cross product, so each triangle's winding is reversed.

use bevy::prelude::{Mat4, Quat, Transform, Vec3};

pub fn position([x, y, z]: [f32; 3]) -> [f32; 3] {
    [x, y, -z]
}

pub fn direction(v: [f32; 3]) -> [f32; 3] {
    position(v)
}

pub fn tangent([x, y, z, w]: [f32; 4]) -> [f32; 4] {
    [x, y, -z, -w]
}

/// Identity on purpose; see the module docs.
pub fn uv(uv: [f32; 2]) -> [f32; 2] {
    uv
}

pub fn rotation([x, y, z, w]: [f32; 4]) -> Quat {
    Quat::from_xyzw(-x, -y, z, w)
}

/// Unity `Quaternion.Euler(x, y, z)` in degrees (z, then x, then y, as the network sends
/// entity rotations), mirrored like [`rotation`].
pub fn euler_degrees([x, y, z]: [f32; 3]) -> Quat {
    let q = Quat::from_euler(
        bevy::math::EulerRot::YXZ,
        y.to_radians(),
        x.to_radians(),
        z.to_radians(),
    );
    rotation(q.to_array()).normalize()
}

/// A Unity local TRS as a Bevy `Transform`.
pub fn transform(position: [f32; 3], rotation_xyzw: [f32; 4], scale: [f32; 3]) -> Transform {
    Transform {
        translation: Vec3::from_array(self::position(position)),
        rotation: self::rotation(rotation_xyzw).normalize(),
        scale: Vec3::from_array(scale),
    }
}

/// A Unity `Matrix4x4f` (row-major, `eRC` at `R * 4 + C`, e.g. a bind pose) conjugated by the Z
/// mirror, so it maps mirrored points as the original maps Unity ones.
pub fn matrix(m: [f32; 16]) -> Mat4 {
    let mirror = Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0));
    mirror * Mat4::from_cols_array(&m).transpose() * mirror
}

/// Reverses each triangle in place; a trailing partial triangle is left alone.
pub fn flip_winding(indices: &mut [u32]) {
    for tri in indices.as_chunks_mut::<3>().0 {
        tri.swap(1, 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-5;

    fn unity_quat_axis_angle(axis: Vec3, angle: f32) -> [f32; 4] {
        Quat::from_axis_angle(axis, angle).to_array()
    }

    /// Mirroring then transforming equals transforming then mirroring (M T M = T').
    #[test]
    fn transform_commutes_with_the_mirror() {
        let mirror = Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0));
        let pos = [1.5, -2.0, 3.25];
        let rot = unity_quat_axis_angle(Vec3::new(0.3, 0.8, -0.5).normalize(), 1.1);
        let scale = [2.0, 0.5, 1.5];
        let unity = Mat4::from_scale_rotation_translation(
            Vec3::from_array(scale),
            Quat::from_array(rot),
            Vec3::from_array(pos),
        );
        let ours = transform(pos, rot, scale).to_matrix();
        let expected = mirror * unity * mirror;
        assert!(ours.abs_diff_eq(expected, EPS), "{ours:?} != {expected:?}");
    }

    /// A row-major Unity TRS matrix converts to the matrix of the converted TRS.
    #[test]
    fn row_major_matrix_matches_the_converted_transform() {
        let (pos, scale) = ([0.5, 2.0, -3.0], [1.0, 2.0, 0.5]);
        let rot = unity_quat_axis_angle(Vec3::new(0.2, -0.9, 0.4).normalize(), 0.8);
        let unity = Mat4::from_scale_rotation_translation(
            Vec3::from_array(scale),
            Quat::from_array(rot),
            Vec3::from_array(pos),
        );
        let row_major = unity.transpose().to_cols_array();
        let ours = transform(pos, rot, scale).to_matrix();
        assert!(matrix(row_major).abs_diff_eq(ours, EPS));
    }

    /// Unity's Euler order: Euler(x, y, z) = Ry * Rx * Rz; a yaw of 90 turns +Z to +X in Unity,
    /// which is Bevy's -Z turned to +X.
    #[test]
    fn euler_matches_unity_order_and_mirror() {
        let unity =
            Quat::from_rotation_y(0.4) * Quat::from_rotation_x(0.3) * Quat::from_rotation_z(0.2);
        let ours = euler_degrees([
            0.3f32.to_degrees(),
            0.4f32.to_degrees(),
            0.2f32.to_degrees(),
        ]);
        assert!(ours.abs_diff_eq(rotation(unity.to_array()), EPS));
        let yaw = euler_degrees([0.0, 90.0, 0.0]);
        let fwd = yaw * Vec3::from_array(direction([0.0, 0.0, 1.0]));
        assert!(fwd.abs_diff_eq(Vec3::X, EPS), "{fwd}");
    }

    #[test]
    fn mirrored_point_lands_where_the_mirrored_transform_puts_it() {
        let rot = unity_quat_axis_angle(Vec3::Y, 0.7);
        let t = transform([0.0, 0.0, 4.0], rot, [1.0; 3]);
        let p = [1.0, 2.0, 3.0];
        let unity_world = Quat::from_array(rot) * Vec3::from_array(p) + Vec3::new(0.0, 0.0, 4.0);
        let ours = t.transform_point(Vec3::from_array(position(p)));
        assert!(ours.abs_diff_eq(Vec3::from_array(position(unity_world.to_array())), EPS));
    }

    /// The bitangent `cross(N, T) * w` must come out as the mirrored Unity bitangent.
    #[test]
    fn tangent_sign_keeps_the_bitangent() {
        let n = [0.0, 0.0, 1.0];
        let t = [1.0, 0.0, 0.0, 1.0];
        let unity_b = Vec3::from_array(n).cross(Vec3::new(t[0], t[1], t[2])) * t[3];
        let (n2, t2) = (Vec3::from_array(direction(n)), tangent(t));
        let ours_b = n2.cross(Vec3::new(t2[0], t2[1], t2[2])) * t2[3];
        assert!(ours_b.abs_diff_eq(Vec3::from_array(direction(unity_b.to_array())), EPS));
    }

    /// (dP/du, dP/dv) of a triangle from its positions and UVs.
    fn uv_gradients(p: [Vec3; 3], t: [[f32; 2]; 3]) -> (Vec3, Vec3) {
        let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
        let (du1, dv1) = (t[1][0] - t[0][0], t[1][1] - t[0][1]);
        let (du2, dv2) = (t[2][0] - t[0][0], t[2][1] - t[0][1]);
        let r = 1.0 / (du1 * dv2 - du2 * dv1);
        ((e1 * dv2 - e2 * dv1) * r, (e2 * du1 - e1 * du2) * r)
    }

    /// Bevy's normal mapping uses `B = w * cross(N, T)` as the direction of increasing V. Take a
    /// Unity triangle whose tangent obeys that rule, convert positions, normal, tangent and UVs,
    /// and the rule must still hold against the converted mesh's own UV gradient.
    #[test]
    fn converted_bitangent_follows_increasing_v() {
        let p = [[0.0, 0.0, 0.0], [2.0, 0.5, 1.0], [0.5, 1.5, 0.2]].map(Vec3::from_array);
        let t = [[0.1, 0.2], [0.9, 0.3], [0.2, 0.8]];
        for flip_u in [false, true] {
            let t = t.map(|[u, v]| [if flip_u { 1.0 - u } else { u }, v]);
            let (dpdu, dpdv) = uv_gradients(p, t);
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
            let w = n.cross(dpdu).dot(dpdv).signum();
            let unity_tangent = [dpdu.x, dpdu.y, dpdu.z, w];

            let p2 = p.map(|v| Vec3::from_array(position(v.to_array())));
            let (_, dpdv2) = uv_gradients(p2, t.map(uv));
            let n2 = Vec3::from_array(direction(n.to_array()));
            let [x, y, z, w2] = tangent(unity_tangent);
            let b2 = n2.cross(Vec3::new(x, y, z)) * w2;
            assert!(
                b2.dot(dpdv2) > 0.0,
                "bitangent points against +V (flip_u {flip_u})"
            );
        }
    }

    /// Unity's front face: `cross(b - a, c - a)` points along the outward normal. After the
    /// mirror and flip, Bevy's counter-clockwise rule must give the mirrored normal.
    #[test]
    fn flipped_winding_keeps_faces_outward() {
        let tri = [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]].map(Vec3::from_array);
        let unity_normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
        let mut idx = [0u32, 1, 2];
        flip_winding(&mut idx);
        let v = idx.map(|i| Vec3::from_array(position(tri[i as usize].to_array())));
        let ours = (v[1] - v[0]).cross(v[2] - v[0]);
        assert!(ours.abs_diff_eq(Vec3::from_array(direction(unity_normal.to_array())), EPS));
    }
}
