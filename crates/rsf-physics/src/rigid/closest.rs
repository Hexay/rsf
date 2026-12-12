//! The physics dispatch's Rigidbody slot 0x28 (0x15b18e0, build 26139947; out/car-sim/cpob.s): the nearest point
//! on the body's shapes' world AABBs. `Rigidbody.ClosestPointOnBounds` and `AddExplosionForce` query it.

use super::bounds::{Geom, world_bounds};
use crate::math::physx::{quat_mul, rotate};
use crate::{Quat, Vec3, quat, v3};

/// A `PxTransform`: rotation `q`, position `p`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub q: Quat,
    pub p: Vec3,
}

/// One PxShape of the actor: its PxShapeFlags (+0x138; slot 0x28 reads every shape), local pose and geometry.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub flags: u8,
    pub local: Pose,
    pub geom: Geom,
}

/// `PxTransform::transform(src)`: `(q · src.q, q.rotate(src.p) + p)`.
pub fn pose_mul(a: Pose, b: Pose) -> Pose {
    Pose { q: quat_mul(a.q, b.q), p: rotate(a.q, b.p) + a.p }
}

/// port: Rigidbody.ClosestPointOnBounds(Vector3) (0x8429c0 → 0xda7ac0 → dispatch slot 0x28) — `(point, sqrDistance)`
/// over `shapes` in getShapes order at the actor's global pose; no shapes: the world centre of mass
/// (`cmass` = getCMassLocalPose's position). `None` when no exact answer exists: an unported geometry, or no
/// shape under FLT_MAX (vanilla then returns its caller's stale stack).
pub fn closest_point_on_bounds(actor: Pose, cmass: Vec3, shapes: &[Shape], point: Vec3) -> Option<(Vec3, f32)> {
    if shapes.is_empty() {
        let c = rotate(actor.q, cmass) + actor.p;
        let d = point - c;
        return Some((c, (d.x * d.x + d.y * d.y) + d.z * d.z));
    }
    let mut best: Option<(Vec3, f32)> = None;
    let mut best_sqr = f32::MAX;
    for shape in shapes {
        let pose = pose_mul(actor, shape.local);
        let (min, max) = world_bounds(&shape.geom, pose.q, pose.p, 1.0)?;
        let (near, sqr) = aabb_closest(min, max, point);
        if best_sqr > sqr {
            best_sqr = sqr;
            best = Some((near, sqr));
        }
    }
    best
}

/// Unity's AABB nearest point from centre/extents: per axis clamp, the squared overshoot summed x, y, z; a point
/// inside answers itself and +0.
fn aabb_closest(min: Vec3, max: Vec3, p: Vec3) -> (Vec3, f32) {
    let axis = |lo: f32, hi: f32, x: f32| {
        let (c, e) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        let d = x - c;
        if -e > d {
            (c + -e, Some((d + e) * (d + e)))
        } else if d > e {
            (c + e, Some((d - e) * (d - e)))
        } else {
            (c + d, None)
        }
    };
    let (x, sx) = axis(min.x, max.x, p.x);
    let (y, sy) = axis(min.y, max.y, p.y);
    let (z, sz) = axis(min.z, max.z, p.z);
    let mut sqr = sx.map_or(0.0, |s| s + 0.0);
    for s in [sy, sz].into_iter().flatten() {
        sqr += s;
    }
    if sqr == 0.0 { (p, 0.0) } else { (v3(x, y, z), sqr) }
}

/// One tools/unity-native physx_oracle `cp` line (fields after the tag) through `closest_point_on_bounds`, as
/// the oracle answers it: point and squared distance (f32 hex), the point 7fc0dead when no shape answered.
#[doc(hidden)]
pub fn oracle_cp_line(fields: &[&str]) -> String {
    let (point, actor, cmass, shapes) = cp_fields(fields);
    let (p, s) = closest_point_on_bounds(actor, cmass, &shapes, point)
        .map_or(([0x7fc0_dead; 3], f32::MAX.to_bits()), |(p, s)| ([p.x, p.y, p.z].map(f32::to_bits), s.to_bits()));
    format!("{:08x} {:08x} {:08x} {s:08x}", p[0], p[1], p[2])
}

/// A `wb` line (a `cp` line's fields) through `bounds::actor_world_bounds` at inflation 1.01, as the oracle answers
/// NpRigidDynamic::getWorldBounds: min, max (f32 hex), 7fc0dead when a shape has no bounds.
#[doc(hidden)]
pub fn oracle_wb_line(fields: &[&str]) -> String {
    let (_, actor, _, shapes) = cp_fields(fields);
    let local = shapes.iter().map(|s| (&s.geom, s.local.q, s.local.p));
    let w = super::bounds::actor_world_bounds(actor.q, actor.p, local, 1.01)
        .map_or([0x7fc0_dead; 6], |(lo, hi)| [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z].map(f32::to_bits));
    w.map(|b| format!("{b:08x}")).join(" ")
}

fn cp_fields(fields: &[&str]) -> (Vec3, Pose, Vec3, Vec<Shape>) {
    let mut t = Tokens(fields.iter());
    let (point, actor, cmass) = (t.vec(), t.pose(), t.vec());
    let shapes: Vec<Shape> = (0..t.int())
        .map(|_| {
            let kind = t.int();
            let local = t.pose();
            let geom = match kind {
                0 => Geom::Sphere { radius: t.f() },
                2 => Geom::Capsule { radius: t.f(), half_height: t.f() },
                3 => Geom::Box { half: t.vec() },
                _ => {
                    // 5: a convex mesh with its PxMeshScale (scale, rotation) after the flags
                    let tight = t.int() & 1 == 1;
                    let (scale, scale_rot) = if kind == 5 { (t.vec(), quat(t.f(), t.f(), t.f(), t.f())) } else { (Vec3::ONE, Quat::IDENTITY) };
                    let (center, extents) = (t.vec(), t.vec());
                    let vertices = (0..t.int()).map(|_| t.vec()).collect();
                    Geom::Convex { center, extents, vertices, tight, scale, scale_rot, mass: Default::default() }
                }
            };
            Shape { flags: 1, local, geom }
        })
        .collect();
    (point, actor, cmass, shapes)
}

struct Tokens<'a>(std::slice::Iter<'a, &'a str>);

impl Tokens<'_> {
    fn f(&mut self) -> f32 {
        f32::from_bits(self.0.next().and_then(|s| u32::from_str_radix(s, 16).ok()).unwrap_or(0))
    }
    fn int(&mut self) -> usize {
        self.0.next().and_then(|s| s.parse().ok()).unwrap_or(0)
    }
    fn vec(&mut self) -> Vec3 {
        v3(self.f(), self.f(), self.f())
    }
    fn pose(&mut self) -> Pose {
        let q = Quat { x: self.f(), y: self.f(), z: self.f(), w: self.f() };
        Pose { q, p: self.vec() }
    }
}
