//! What an overlap's pruner walk tests a node's box with: `Sq::BVHPruner::overlap` (UnityPlayer.so
//! 26139947 0x1f90f10) switches on the query's geometry, a sphere at 0x1f90f5a.

use super::entities::bounds;
use crate::math::{Aabb, Vec3, v3};
use crate::shape::{Collider, Volume};

pub(crate) enum NodeTest {
    /// The volume's AABB: a trigger's simulation overlap, and TODO(exact) a capsule's or box's query
    /// (`CapsuleAABBTest`, `OBBAABBTest` over the shape grown by 1 %), looser than PhysX's but for that 1 %.
    Bounds(Aabb),
    Sphere { center: Vec3, radius2: f32 },
}

impl NodeTest {
    pub(crate) fn query(volume: &Volume) -> NodeTest {
        match volume {
            Volume::Sphere { center, radius } => NodeTest::Sphere { center: *center, radius2: radius * radius },
            _ => NodeTest::bounds(volume),
        }
    }

    pub(crate) fn bounds(volume: &Volume) -> NodeTest {
        NodeTest::Bounds(volume.aabb())
    }

    pub(super) fn meets(&self, node: &Aabb) -> bool {
        match self {
            NodeTest::Bounds(query) => node.intersects(query),
            NodeTest::Sphere { center, radius2 } => sphere_meets(*center, *radius2, node),
        }
    }

    /// Whether a collider no dumped node stands for passes the test on the box it would have.
    pub(crate) fn admits(&self, c: &Collider) -> bool {
        match self {
            NodeTest::Bounds(_) => true,
            NodeTest::Sphere { .. } => {
                let ((lo, hi), _) = bounds(c, &c.geom.aabb());
                self.meets(&Aabb { min: v3(lo[0], lo[1], lo[2]), max: v3(hi[0], hi[1], hi[2]) })
            }
        }
    }
}

/// `Gu::SphereAABBTest`: a sphere touching a flat mesh can fail it by its rounding, and is then not reported.
fn sphere_meets(center: Vec3, radius2: f32, b: &Aabb) -> bool {
    let (offset, e) = (center - (b.min + b.max) * 0.5, (b.max - b.min) * 0.5);
    let d = offset - offset.min(e).max(v3(-e.x, -e.y, -e.z));
    d.y * d.y + (d.x * d.x + d.z * d.z) <= radius2
}
