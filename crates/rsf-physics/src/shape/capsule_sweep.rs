//! Whether a swept capsule meets a collider (`Physics.CapsuleCastNonAlloc` finding any). PhysX sweeps a capsule over a
//! mesh's triangles facing it; one it touches at the start counts from both sides, as `NonAlloc` reports distance 0.

use super::posed_mesh::{Hull, mesh_candidates};
use super::{Geom, Volume};
use crate::math::{Aabb, Vec3};
use crate::mesh::convex_query::Moved;
use crate::narrow::box_cast::{Swept, cast_swept};
use crate::narrow::gjk::Support;

/// The capsule `a`-`b` moved along unit `dir` over `max`.
pub(crate) struct CapsuleSweep {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
    pub dir: Vec3,
    pub max: f32,
}

impl CapsuleSweep {
    pub(crate) fn bounds(&self) -> Aabb {
        let r = Vec3::ONE * self.radius;
        let end = self.dir * self.max;
        let all = Aabb::of_points([self.a, self.b, self.a + end, self.b + end]);
        Aabb { min: all.min - r, max: all.max + r }
    }

    fn meets(&self, shape: &(impl Support + ?Sized), margin: f32) -> bool {
        cast_swept(|by| [self.a + by, self.b + by], self.dir, self.max, shape, margin + self.radius) != Swept::Miss
    }
}

impl Geom {
    pub(crate) fn meets_capsule_sweep(&self, s: &CapsuleSweep) -> bool {
        if let Some(hull) = self.cooked_hull() {
            return hull.sweep(&Moved::capsule(s.a, s.b, s.radius), s.dir, s.max).is_some();
        }
        if self.overlaps(&Volume::Capsule { a: s.a, b: s.b, radius: s.radius }) {
            return true;
        }
        match self {
            Geom::Sphere { center, radius } => s.meets(center, *radius),
            Geom::Capsule { a, b, radius, .. } => s.meets(&[*a, *b], *radius),
            Geom::Box(other) => s.meets(other, 0.0),
            Geom::Mesh { mesh, position, rotation, scale, convex: true } => {
                s.meets(&Hull { mesh, position: *position, rotation: *rotation, scale: *scale }, 0.0)
            }
            Geom::Mesh { mesh, position, rotation, scale, convex: false } => {
                let flips = scale.x * scale.y * scale.z < 0.0;
                let mut met = false;
                mesh_candidates(mesh, *position, *rotation, *scale, &s.bounds(), |t| {
                    let facing = (t[1] - t[0]).cross(t[2] - t[0]).dot(s.dir);
                    met = met || (if flips { facing > 0.0 } else { facing < 0.0 }) && s.meets(&t, 0.0);
                });
                met
            }
        }
    }
}
