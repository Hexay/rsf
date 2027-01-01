//! Overlap of two placed colliders, as a trigger pair tests them.

use super::Geom;
use super::posed_mesh::Hull;
use crate::mesh::convex_query::Moved;
use crate::narrow::gjk::{Support, distance};

impl Geom {
    /// Calls `f` with the shape's convex core and radius; `None` for a non-convex mesh.
    fn with_core<R>(&self, f: impl FnOnce(&dyn Support, f32) -> R) -> Option<R> {
        Some(match self {
            Geom::Box(obb) => f(obb, 0.0),
            Geom::Sphere { center, radius } => f(center, *radius),
            Geom::Capsule { a, b, radius, .. } => f(&[*a, *b], *radius),
            Geom::Mesh { mesh, position, rotation, scale, convex: true } => {
                f(&Hull { mesh, position: *position, rotation: *rotation, scale: *scale }, 0.0)
            }
            Geom::Mesh { convex: false, .. } => return None,
        })
    }

    /// A sphere, capsule or box as PhysX's queries take it; a capsule's x points at its `a`, PhysX's `p0`.
    fn moved(&self) -> Option<Moved> {
        match *self {
            Geom::Sphere { center, radius } => Some(Moved::sphere(center, radius)),
            Geom::Capsule { a, b, radius, .. } => Some(Moved::capsule(b, a, radius)),
            Geom::Box(obb) => Some(Moved::obb(&obb)),
            Geom::Mesh { .. } => None,
        }
    }

    /// Whether two convex shapes overlap; false if either is a non-convex mesh (Unity has no such trigger).
    /// TODO(exact): two hulls (`intersectConvexConvex`) still go by their source vertices
    pub fn touches(&self, other: &Geom) -> bool {
        for (hull, shape) in [(self, other), (other, self)] {
            if let Some((hull, shape)) = hull.cooked_hull().zip(shape.moved()) {
                return hull.overlaps(&shape);
            }
        }
        self.with_core(|a, ra| other.with_core(|b, rb| distance(a, b).0 <= ra + rb)).flatten().unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::math::{Quat, v3};
    use crate::mesh::TriMesh;

    fn capsule(x: f32, z: f32) -> Geom {
        Geom::Capsule { a: v3(x, 0.5, z), b: v3(x, 1.3, z), radius: 0.5, physx: None }
    }

    #[test]
    fn a_capsule_in_the_bounds_but_off_the_hull_does_not_touch() -> Result<(), &'static str> {
        let verts = vec![v3(0.0, 0.0, 0.0), v3(10.0, 0.0, 0.0), v3(0.0, 0.0, 10.0), v3(0.0, 10.0, 0.0)];
        let mesh = Arc::new(TriMesh::new(verts, &[0, 1, 2, 0, 3, 1, 0, 2, 3, 1, 3, 2]).ok_or("mesh")?);
        let hull = Geom::Mesh { mesh, position: v3(0.0, 0.0, 0.0), rotation: Quat::IDENTITY, scale: v3(1.0, 1.0, 1.0), convex: true };
        assert!(hull.touches(&capsule(2.0, 2.0)));
        assert!(!hull.touches(&capsule(9.0, 9.0)));
        Ok(())
    }
}
