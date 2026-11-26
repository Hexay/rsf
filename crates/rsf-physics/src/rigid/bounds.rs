//! `PxGeometryQuery::getWorldBounds(geom, pose, inflation)` (0x2021870, build 26139947): `Gu::computeBounds`
//! (0x201ec50, GuBounds.cpp) with contact offset 0 under PX_SIMD_GUARD's MXCSR 0x9fc0 (flush-to-zero,
//! denormals-are-zero). Every arithmetic op goes through [`Fz`] for that.

use std::ops::{Add, Mul, Neg, Sub};

use crate::{Quat, Vec3, quat, v3};

/// A shape's geometry as `computeBounds` reads it (the types a car body carries).
#[derive(Debug, Clone, PartialEq)]
pub enum Geom {
    Sphere { radius: f32 },
    Capsule { radius: f32, half_height: f32 },
    Box { half: Vec3 },
    /// `PxConvexMeshGeometry`: the hull's padded local bounds and vertices, `tight` = eTIGHT_BOUNDS, `scale` the
    /// PxMeshScale's scale and rotation (the rotation is read only when the scale is not identity), `mass` the
    /// mesh's mass information (mass.rs).
    Convex { center: Vec3, extents: Vec3, vertices: Vec<Vec3>, tight: bool, scale: Vec3, scale_rot: Quat, mass: super::mass::ConvexMass },
}

/// One f32 op under FTZ/DAZ: denormal inputs read as signed zero, a tiny result (x86 detects tininess after
/// rounding) becomes signed zero.
#[derive(Debug, Clone, Copy)]
struct Fz(f32);

fn daz(x: f32) -> f32 {
    if x.is_subnormal() { 0.0f32.copysign(x) } else { x }
}

/// `r` = the op rounded with gradual underflow, `exact` = the exact result (f64 is exact for one f32 mul, and for
/// an f32 add whose result is this small).
fn ftz(r: f32, exact: f64) -> f32 {
    if r.abs() > f32::MIN_POSITIVE {
        return r;
    }
    // scaled into the normal range, the cast rounds to 24 bits as if the exponent were unbounded
    let unbounded = (exact * 2f64.powi(100)) as f32;
    if unbounded.abs() < f32::MIN_POSITIVE * 2f32.powi(100) { 0.0f32.copysign(r) } else { r }
}

impl Add for Fz {
    type Output = Fz;
    fn add(self, o: Fz) -> Fz {
        let (a, b) = (daz(self.0), daz(o.0));
        Fz(ftz(a + b, f64::from(a) + f64::from(b)))
    }
}

impl Sub for Fz {
    type Output = Fz;
    fn sub(self, o: Fz) -> Fz {
        let (a, b) = (daz(self.0), daz(o.0));
        Fz(ftz(a - b, f64::from(a) - f64::from(b)))
    }
}

impl Mul for Fz {
    type Output = Fz;
    fn mul(self, o: Fz) -> Fz {
        let (a, b) = (daz(self.0), daz(o.0));
        Fz(ftz(a * b, f64::from(a) * f64::from(b)))
    }
}

impl Neg for Fz {
    type Output = Fz;
    fn neg(self) -> Fz {
        Fz(-self.0)
    }
}

impl Fz {
    /// `_mm_max_ps(self, o)`: `o` unless `self > o`.
    fn max(self, o: Fz) -> Fz {
        let (a, b) = (daz(self.0), daz(o.0));
        Fz(if a > b { a } else { b })
    }

    /// `_mm_min_ps(self, o)`: `o` unless `self < o`.
    fn min(self, o: Fz) -> Fz {
        let (a, b) = (daz(self.0), daz(o.0));
        Fz(if a < b { a } else { b })
    }

    /// `V4Abs`: `max(x, 0 − x)`.
    fn abs_v(self) -> Fz {
        self.max(Fz(0.0) - self)
    }
}

type V = [Fz; 3];

fn vz(v: Vec3) -> V {
    [Fz(v.x), Fz(v.y), Fz(v.z)]
}

fn lanes(f: impl Fn(usize) -> Fz) -> V {
    [f(0), f(1), f(2)]
}

/// `PxMat33Padded(q)`'s columns (see math::physx::mat33_padded), under FTZ.
fn padded(q: Quat) -> [V; 3] {
    let (x, y, z, w) = (Fz(q.x), Fz(q.y), Fz(q.z), Fz(q.w));
    let (x2, y2, z2, w2) = (x + x, y + y, z + z, w + w);
    let zero = Fz(0.0);
    let (xw, yw, zw, ww) = (x2 * w + zero, y2 * w + zero, z2 * w + zero, w2 * w + Fz(-1.0));
    [
        [x * x2 + ww, y * x2 + zw, z * x2 + -yw],
        [x * y2 + -zw, y * y2 + ww, z * y2 + xw],
        [x * z2 + yw, y * z2 + -xw, z * z2 + ww],
    ]
}

/// `multiply3x3V(p, m)`: `(c0·x + c1·y) + c2·z`.
fn mul3x3(m: &[V; 3], p: V) -> V {
    lanes(|i| m[0][i] * p[0] + m[1][i] * p[1] + m[2][i] * p[2])
}

/// `(|c0·e.x| + |c1·e.y|) + |c2·e.z|` (`basisExtentV` before its offset, `transformNoEmptyTestV`).
fn basis_extent(m: &[V; 3], e: V) -> V {
    lanes(|i| (m[0][i] * e[0]).abs_v() + (m[1][i] * e[1]).abs_v() + (m[2][i] * e[2]).abs_v())
}

/// `PxQuat::getBasisVector0`, under FTZ.
fn basis0(q: Quat) -> V {
    let (x, y, z, w) = (Fz(q.x), Fz(q.y), Fz(q.z), Fz(q.w));
    let (x2, w2) = (x + x, w + w);
    [x * x2 + (w * w2 + Fz(-1.0)), x2 * y + z * w2, x2 * z - w2 * y]
}

fn out(v: V) -> Vec3 {
    v3(v[0].0, v[1].0, v[2].0)
}

/// The convex vertex matrix: `PxMat33Padded(q)`, times `PxMeshScale::toMat33()` when the scale is not identity
/// (`computeScaledMatrix`, inlined on the tight path; `transformNoEmptyTest` 0x201f9b0 on the other).
fn mesh_rot(q: Quat, scale: Vec3, rot: Quat) -> [V; 3] {
    let m = padded(q);
    if !non_identity(scale) {
        return m;
    }
    let r = mat33(rot);
    let s = vz(scale);
    // toMat33: transpose(r) with column i scaled by s[i], times r
    let t: [V; 3] = [0, 1, 2].map(|i| lanes(|k| r[k][i] * s[i]));
    let ts = [0, 1, 2].map(|j| mul3x3(&t, r[j]));
    [0, 1, 2].map(|j| mul3x3(&m, ts[j]))
}

/// `PxMat33(const PxQuat&)`'s columns, under FTZ.
fn mat33(q: Quat) -> [V; 3] {
    let (x, y, z, w) = (Fz(q.x), Fz(q.y), Fz(q.z), Fz(q.w));
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, yy, zz) = (x2 * x, y2 * y, z2 * z);
    let (xy, xz, xw) = (x2 * y, x2 * z, x2 * w);
    let (yz, yw, zw) = (y2 * z, y2 * w, z2 * w);
    let one = Fz(1.0);
    [[one - yy - zz, xy + zw, xz - yw], [xy - zw, one - xx - zz, yz + xw], [xz + yw, yz - xw, one - xx - yy]]
}

/// `isNonIdentity(scale)`: any component's bits other than 1.0's.
fn non_identity(s: Vec3) -> bool {
    [s.x, s.y, s.z].iter().any(|c| c.to_bits() != 1.0f32.to_bits())
}

/// `PxGeometryQuery::getWorldBounds` (0x2021870 → Gu::computeBounds 0x201ec50), native under the ported
/// `rigid::closest::closest_point_on_bounds` — `(min, max)` of `geom` at the
/// pose (`q`, `p`); `None` for a tight convex mesh without vertices.
pub fn world_bounds(geom: &Geom, q: Quat, p: Vec3, inflation: f32) -> Option<(Vec3, Vec3)> {
    let (pos, infl, offset) = (vz(p), Fz(inflation), Fz(0.0));
    let centered = |ext: V| Some((out(lanes(|i| pos[i] - ext[i])), out(lanes(|i| pos[i] + ext[i]))));
    match geom {
        Geom::Sphere { radius } => {
            let e = (Fz(*radius) + offset) * infl;
            centered([e; 3])
        }
        Geom::Capsule { radius, half_height } => {
            let d = basis0(q);
            centered(lanes(|i| (Fz(d[i].0.abs()) * Fz(*half_height) + Fz(*radius) + offset) * infl))
        }
        Geom::Box { half } => {
            let e = basis_extent(&padded(q), vz(*half));
            centered(lanes(|i| (e[i] + offset) * infl))
        }
        Geom::Convex { center, extents, tight: false, scale, scale_rot, .. } => {
            let m = mesh_rot(q, *scale, *scale_rot);
            let c = mul3x3(&m, vz(*center));
            let o = lanes(|i| c[i] + pos[i]);
            let e = basis_extent(&m, vz(*extents));
            let e = lanes(|i| (e[i] + offset) * infl);
            Some((out(lanes(|i| o[i] - e[i])), out(lanes(|i| o[i] + e[i]))))
        }
        Geom::Convex { vertices, tight: true, scale, scale_rot, .. } => {
            let m = mesh_rot(q, *scale, *scale_rot);
            let (first, rest) = vertices.split_first()?;
            let v0 = mul3x3(&m, vz(*first));
            let (mut lo, mut hi) = (v0, v0);
            for v in rest {
                let w = mul3x3(&m, vz(*v));
                lo = lanes(|i| lo[i].min(w[i]));
                hi = lanes(|i| hi[i].max(w[i]));
            }
            let lo = lanes(|i| lo[i] - offset + pos[i]);
            let hi = lanes(|i| hi[i] + offset + pos[i]);
            let c = lanes(|i| (hi[i] + lo[i]) * Fz(0.5));
            let e = lanes(|i| (hi[i] - lo[i]) * (Fz(0.5) * infl));
            Some((out(lanes(|i| c[i] - e[i])), out(lanes(|i| c[i] + e[i]))))
        }
    }
}

/// `actorPose · localPose` (`PxTransform::transform`: `PxQuat` operator*, `PxQuat::rotate`) under FTZ.
fn pose_mul(aq: Quat, ap: Vec3, bq: Quat, bp: Vec3) -> (Quat, Vec3) {
    let (ax, ay, az, aw) = (Fz(aq.x), Fz(aq.y), Fz(aq.z), Fz(aq.w));
    let (bx, by, bz, bw) = (Fz(bq.x), Fz(bq.y), Fz(bq.z), Fz(bq.w));
    let q = [
        aw * bx + bw * ax + ay * bz - by * az,
        aw * by + bw * ay + az * bx - bz * ax,
        aw * bz + bw * az + ax * by - bx * ay,
        aw * bw - ax * bx - ay * by - az * bz,
    ];
    let v = vz(bp);
    let (vx, vy, vz_) = (Fz(2.0) * v[0], Fz(2.0) * v[1], Fz(2.0) * v[2]);
    let w2 = aw * aw - Fz(0.5);
    let dot2 = ax * vx + ay * vy + az * vz_;
    let r = [
        vx * w2 + (ay * vz_ - az * vy) * aw + ax * dot2,
        vy * w2 + (az * vx - ax * vz_) * aw + ay * dot2,
        vz_ * w2 + (ax * vy - ay * vx) * aw + az * dot2,
    ];
    let p = vz(ap);
    (quat(q[0].0, q[1].0, q[2].0, q[3].0), out(lanes(|i| r[i] + p[i])))
}

/// Native NpRigidDynamic::getWorldBounds (vfunc +0x50, 0x1ebcbd0 → NpShapeManager::getWorldBounds 0x1ed68b0), all
/// under PX_SIMD_GUARD: from PxBounds3::empty(), each shape's `computeBounds` at `actor · local` (inflation 1)
/// joined by minss/maxss with the running bounds first, then centre `(min+max)·0.5` ± `((max−min)·0.5)·inflation`.
/// `None` when a shape has no bounds (a tight convex mesh without vertices).
pub fn actor_world_bounds<'a>(actor_q: Quat, actor_p: Vec3, shapes: impl IntoIterator<Item = (&'a Geom, Quat, Vec3)>, inflation: f32) -> Option<(Vec3, Vec3)> {
    let big = f32::from_bits(0x7e7f_ffff);
    let (mut lo, mut hi) = ([Fz(big); 3], [Fz(-big); 3]);
    for (geom, q, p) in shapes {
        let (wq, wp) = pose_mul(actor_q, actor_p, q, p);
        let (mn, mx) = world_bounds(geom, wq, wp, 1.0)?;
        let (mn, mx) = (vz(mn), vz(mx));
        lo = lanes(|i| lo[i].min(mn[i]));
        hi = lanes(|i| hi[i].max(mx[i]));
    }
    let c = lanes(|i| (lo[i] + hi[i]) * Fz(0.5));
    let e = lanes(|i| ((hi[i] - lo[i]) * Fz(0.5)) * Fz(inflation));
    Some((out(lanes(|i| c[i] - e[i])), out(lanes(|i| c[i] + e[i]))))
}
