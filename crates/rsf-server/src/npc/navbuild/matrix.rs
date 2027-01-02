//! `Transform.localToWorldMatrix` of a baked collider chain, and the source transform
//! `DoInitialWorkOnMainThread` gives each collider kind.

use rsf_nav::build::tile::{Mat4, mul_mat, mul_point, translate};
use rsf_physics::library::{PartShape, Trs};
use rsf_physics::math::unity::normalize_on_store;

/// `Matrix4x4.TRS` (native `QuaternionToMatrix`, columns scaled).
pub fn trs(t: &Trs) -> Mat4 {
    let q = t.rotation;
    let (x2, y2, z2) = (q.x * 2.0, q.y * 2.0, q.z * 2.0);
    let (xx, yy, zz) = (q.x * x2, q.y * y2, q.z * z2);
    let (xy, xz, yz) = (q.x * y2, q.x * z2, q.y * z2);
    let (wx, wy, wz) = (q.w * x2, q.w * y2, q.w * z2);
    let s = t.scale;
    [
        [(1.0 - (yy + zz)) * s.x, (xy + wz) * s.x, (xz - wy) * s.x, 0.0],
        [(xy - wz) * s.y, (1.0 - (xx + zz)) * s.y, (yz + wx) * s.y, 0.0],
        [(xz + wy) * s.z, (yz - wx) * s.z, (1.0 - (xx + yy)) * s.z, 0.0],
        [t.position.x, t.position.y, t.position.z, 1.0],
    ]
}

fn mul_affine(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut o = [[0.0; 4]; 4];
    for c in 0..4 {
        for r in 0..3 {
            o[c][r] = a[0][r] * b[c][0] + a[1][r] * b[c][1] + a[2][r] * b[c][2] + if c == 3 { a[3][r] } else { 0.0 };
        }
    }
    o[3][3] = 1.0;
    o
}

/// The leaf's `localToWorldMatrix` under `root` (root rotation normalised on store), composed leaf
/// upward.
pub fn chain(root: &Trs, chain: &[Trs]) -> Mat4 {
    stored_chain(&Trs { rotation: normalize_on_store(root.rotation), ..*root }, chain)
}

/// [`chain`] under a root whose rotation is the one its Transform holds (storing it again is not idempotent).
pub fn stored_chain(root: &Trs, chain: &[Trs]) -> Mat4 {
    let mut levels = chain.iter().rev().chain(std::iter::once(root)).map(trs);
    let leaf = levels.next().unwrap_or_else(|| trs(root));
    levels.fold(leaf, |child, l| mul_affine(&l, &child))
}

/// A primitive collider on a GameObject at `m` as `DoInitialWorkOnMainThread`'s box source: (size,
/// `m · Translate(center)`); `None` for a mesh.
pub fn primitive(shape: &PartShape, m: &Mat4) -> Option<([f32; 3], Mat4)> {
    let boxed = |c: rsf_physics::Vec3, size: [f32; 3]| (size, mul_mat(m, &translate([c.x, c.y, c.z])));
    Some(match *shape {
        PartShape::Mesh { .. } => return None,
        PartShape::Box { center, size } => boxed(center, [size.x, size.y, size.z]),
        PartShape::Sphere { center, radius } => {
            let d = radius * 2.0;
            boxed(center, [d, d, d])
        }
        PartShape::Capsule { center, radius, height, direction } => {
            let d = radius * 2.0;
            boxed(center, match direction {
                0 => [height, d, d],
                2 => [d, d, height],
                _ => [d, height, d],
            })
        }
    })
}

/// A sphere's or capsule's world geometry at `m` (PhysX: radius × the largest cross-axis scale).
pub fn round(shape: &PartShape, m: &Mat4) -> super::statics::Round {
    use super::statics::Round;
    let col = |i: usize| (m[i][0] * m[i][0] + m[i][1] * m[i][1] + m[i][2] * m[i][2]).sqrt();
    let at = |c: rsf_physics::Vec3| -> [f32; 3] { mul_point(m, [c.x, c.y, c.z]).into() };
    match *shape {
        PartShape::Sphere { center, radius } => Round::Swept(at(center), at(center), radius * col(0).max(col(1)).max(col(2))),
        PartShape::Capsule { center, radius, height, direction } => {
            let d = usize::from(direction.min(2));
            let r = radius * (0..3).filter(|&i| i != d).map(col).fold(0.0, f32::max);
            let half = (0.5 * height * col(d) - r).max(0.0) / col(d).max(f32::MIN_POSITIVE);
            let mut a = [center.x, center.y, center.z];
            let mut b = a;
            a[d] -= half;
            b[d] += half;
            Round::Swept(mul_point(m, a).into(), mul_point(m, b).into(), r)
        }
        _ => Round::No,
    }
}

/// A centred box's local (min, max).
pub fn half_box(size: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    (size.map(|s| -0.5 * s), size.map(|s| 0.5 * s))
}

/// World AABB of the local box (lo, hi) at `m`.
pub fn world_aabb(m: &Mat4, (lo, hi): ([f32; 3], [f32; 3])) -> ([f32; 3], [f32; 3]) {
    let (mut a, mut b) = ([f32::MAX; 3], [f32::MIN; 3]);
    for k in 0..8 {
        let p = [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }];
        let w = mul_point(m, p);
        for (i, v) in [w.x, w.y, w.z].into_iter().enumerate() {
            a[i] = a[i].min(v);
            b[i] = b[i].max(v);
        }
    }
    (a, b)
}
