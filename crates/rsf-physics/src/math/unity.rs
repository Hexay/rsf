//! UnityEngine native spellings: `Quaternion.Euler`, the Transform store-normalise and the
//! hierarchy's point composition.
//!
//! Provenance: copied from rust-seed-reversal `worldgen/src/unity/quat.rs` and
//! `unity/quat/native.rs` (transcribed from UnityPlayer.dll there; see that repo's
//! docs/spec/NATIVE-READING.md). Keep in step by hand.

use super::vec::{Quat, Vec3, quat, v3};

/// `Quaternion.Euler(x, y, z)` in degrees. The degree-to-radian products are managed (wide, narrowed
/// at the `Vector3` store); `EulerToQuaternion` is native f32 ZXY.
pub fn euler(x: f32, y: f32, z: f32) -> Quat {
    let radians = |degrees: f32| (degrees as f64 * (std::f32::consts::PI / 180.0) as f64) as f32;
    euler_to_quaternion(radians(x), radians(y), radians(z))
}

// Gotcha: `sin`/`cos` must be the f32 libm entry points (UCRT on windows-msvc), not a wide spelling.
pub fn euler_to_quaternion(x: f32, y: f32, z: f32) -> Quat {
    let half = |v: f32| ((v / 2.0).sin(), (v / 2.0).cos());
    let ((sx, cx), (sy, cy), (sz, cz)) = (half(x), half(y), half(z));
    let qx = quat(sx, 0.0, 0.0, cx);
    let qy = quat(0.0, sy, 0.0, cy);
    let qz = quat(0.0, 0.0, sz, cz);
    qy.mul_native(qx).mul_native(qz)
}

/// The normalise a Transform applies when it stores a rotation (`Instantiate`'s
/// SetPositionAndRotation): SSE lanes summing squares in a rotated order, `sqrtps`, `divps`.
pub fn normalize_on_store(q: Quat) -> Quat {
    let (a, b, c, d) = (q.x * q.x, q.y * q.y, q.z * q.z, q.w * q.w);
    // At or below 1e-30 a lane takes the identity's (`w` = 1).
    let lane = |v: f32, dot: f32, identity: f32| if 1e-30 < dot { v / dot.sqrt() } else { identity };
    let xz = (c + d) + (a + b);
    let yw = (d + a) + (b + c);
    quat(lane(q.x, xz, 0.0), lane(q.y, yw, 0.0), lane(q.z, xz, 0.0), lane(q.w, yw, 1.0))
}

/// The hierarchy's quaternion product `a * b` (`Transform.rotation` per level, Linux UnityPlayer.so
/// SIMD order; rsf-server's `transform` oracle rows). Fold it child-upward: `root * (r1 * (r2 * …))`.
pub fn mul_hierarchy(a: Quat, b: Quat) -> Quat {
    quat(
        -(((b.y * a.z - b.z * a.y) - b.x * a.w) - b.w * a.x),
        -(((b.z * a.x - b.x * a.z) - b.y * a.w) - b.w * a.y),
        -(((b.x * a.y - b.z * a.w) - b.w * a.z) - b.y * a.x),
        ((b.w * a.w - b.x * a.x) - b.z * a.z) - b.y * a.y,
    )
}

/// One level of `Transform.position` for a child: `local` scaled by the parent's stored scale,
/// rotated by the parent's rotation `q`, then the parent's position added (`CalculateGlobalPosition`).
/// Apply child-upward, once per ancestor.
pub fn transform_point_native(
    q: Quat,
    parent_position: Vec3,
    parent_scale: Vec3,
    local: Vec3,
) -> Vec3 {
    let p = v3(
        local.x * parent_scale.x,
        local.y * parent_scale.y,
        local.z * parent_scale.z,
    );
    let r = rotate_native(q, p);
    v3(
        r.x + parent_position.x,
        r.y + parent_position.y,
        r.z + parent_position.z,
    )
}

/// The hierarchy's SIMD rotate (`TransformPoint`/`TransformDirection` per level): columns from
/// `±2` products, `(c2·z + c1·y) + (c0·x + p)`.
pub fn rotate_native(q: Quat, p: Vec3) -> Vec3 {
    let (x, y, z, w) = (q.x, q.y, q.z, q.w);
    let c0 = v3(
        (y * -2.0) * y - (z * 2.0) * z,
        (y * 2.0) * x - (z * -2.0) * w,
        (y * -2.0) * w - (z * -2.0) * x,
    );
    let c1 = v3(
        (z * -2.0) * w - (x * -2.0) * y,
        (z * -2.0) * z - (x * 2.0) * x,
        (z * 2.0) * y - (x * -2.0) * w,
    );
    let c2 = v3(
        (x * 2.0) * z - (y * -2.0) * w,
        (x * -2.0) * w - (y * -2.0) * z,
        (x * -2.0) * x - (y * 2.0) * y,
    );
    v3(
        (c0.x * p.x + p.x) + (c1.x * p.y + c2.x * p.z),
        (c0.y * p.x + p.y) + (c1.y * p.y + c2.y * p.z),
        (c0.z * p.x + p.z) + (c1.z * p.y + c2.z * p.z),
    )
}

/// `Matrix4x4.Rotate(q)` times `v`, rows summed `(m0·x + m1·y) + m2·z` (`MultiplyPoint3`).
pub fn matrix_rotate(q: Quat, v: Vec3) -> Vec3 {
    let (x, y, z, w) = (q.x, q.y, q.z, q.w);
    let (x2, y2, z2) = (x * 2.0, y * 2.0, z * 2.0);
    let (xx, yy, zz, xy, xz, yz, wx, wy, wz) = (x * x2, y * y2, z * z2, x * y2, x * z2, y * z2, w * x2, w * y2, w * z2);
    let row = |a: f32, b: f32, c: f32| a * v.x + b * v.y + c * v.z;
    v3(
        row(1.0 - (yy + zz), xy - wz, xz + wy),
        row(xy + wz, 1.0 - (xx + zz), yz - wx),
        row(xz - wy, yz + wx, 1.0 - (xx + yy)),
    )
}

/// A collider point `c` (in a body's frame) as Unity hands PhysX the shape's local position: out
/// through the body's localToWorld (`p`, `q`) and back through its worldToLocal, in f32. Far from
/// the origin it lands on the world's ulp grid (research/physx-spike.md § Mapping 1).
pub fn local_in_body(p: Vec3, q: Quat, c: Vec3) -> Vec3 {
    let inv = Quat { x: -q.x, y: -q.y, z: -q.z, w: q.w };
    matrix_rotate(inv, matrix_rotate(q, c) + p) + matrix_rotate(inv, -p)
}

/// `Vector3.normalized` under Mono: wide magnitude narrowed to float, zero at or below `kEpsilon`
/// (1e-5), then wide divides. `new Ray(origin, dir)` normalises its direction this way.
pub fn normalized_managed(v: Vec3) -> Vec3 {
    let (x, y, z) = (v.x as f64, v.y as f64, v.z as f64);
    let magnitude = (x * x + y * y + z * z).sqrt() as f32;
    if magnitude.is_nan() || magnitude <= 1e-5 {
        return Vec3::ZERO;
    }
    let m = magnitude as f64;
    v3((x / m) as f32, (y / m) as f32, (z / m) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pure_yaw_is_sin_cos_of_the_half_angle() {
        let q = euler(0.0, 90.0, 0.0);
        let half = (90.0f32 * (std::f32::consts::PI / 180.0)) / 2.0;
        assert_eq!(q, quat(0.0, half.sin(), 0.0, half.cos()));
    }

    #[test]
    fn store_normalise_leaves_a_unit_axis_quaternion_alone() {
        assert_eq!(normalize_on_store(Quat::IDENTITY), Quat::IDENTITY);
        assert_eq!(
            normalize_on_store(quat(0.0, 2.0, 0.0, 0.0)),
            quat(0.0, 1.0, 0.0, 0.0)
        );
    }

    #[test]
    fn identity_parent_composes_to_scale_plus_offset() {
        let p = transform_point_native(
            Quat::IDENTITY,
            v3(1.0, 2.0, 3.0),
            v3(2.0, 2.0, 2.0),
            v3(1.0, 0.0, 0.0),
        );
        assert_eq!(p, v3(3.0, 2.0, 3.0));
    }
}
