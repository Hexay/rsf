//! `Collider.ClosestPoint` (PhysX `PxGeometryQuery::pointDistance`): a point inside or on the
//! collider comes back unchanged. f32, bit-exact on cooked hulls.

use super::Geom;
use rsf_cast::MonoClamp;
use super::posed_mesh::Hull;
use crate::math::Vec3;
use crate::narrow::gjk::{Support, distance};

/// Around a core point `c` (a sphere's centre, a capsule's segment point) at radius `r`.
fn around(p: Vec3, c: Vec3, r: f32) -> Vec3 {
    let delta = p - c;
    let d = delta.length();
    if d <= r { p } else { c + delta * (r / d) }
}

impl Geom {
    /// port: Collider.ClosestPoint — a non-convex mesh returns `p` (Unity supports only
    /// primitives and convex meshes there).
    pub fn closest_point(&self, p: Vec3) -> Vec3 {
        match self {
            Geom::Box(obb) => {
                let local = obb.rotation.rotate_inv(p - obb.center);
                let h = obb.half;
                let clamped = Vec3 { x: local.x.mono_clamp(-h.x, h.x), y: local.y.mono_clamp(-h.y, h.y), z: local.z.mono_clamp(-h.z, h.z) };
                if clamped == local { p } else { obb.center + obb.rotation.rotate(clamped) }
            }
            Geom::Sphere { center, radius } => around(p, *center, *radius),
            Geom::Capsule { a, b, radius, .. } => {
                let ab = *b - *a;
                let len = ab.dot(ab);
                let t = if len > 0.0 { ((p - *a).dot(ab) / len).mono_clamp(0.0, 1.0) } else { 0.0 };
                around(p, *a + ab * t, *radius)
            }
            Geom::Mesh { mesh, position, rotation, scale, convex: true } => {
                if let Some(hull) = self.cooked_hull() {
                    return hull.closest_point(p).unwrap_or(p);
                }
                let hull = Hull { mesh, position: *position, rotation: *rotation, scale: *scale };
                let (d, on_hull, _) = distance(&hull, &p);
                // GJK can stop early inside; a true gap has nothing of the hull beyond p along it
                let n = (p - on_hull) * (1.0 / d.max(f32::MIN_POSITIVE));
                let inside = d == 0.0 || hull.support(n).dot(n) > p.dot(n) + 1e-6;
                if inside { p } else { on_hull }
            }
            Geom::Mesh { convex: false, .. } => p,
        }
    }
}

#[cfg(test)]
#[path = "closest_tests.rs"]
mod tests;
