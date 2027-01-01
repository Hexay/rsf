//! What an overlap's pruner walk tests a node's box with: `Sq::BVHPruner::overlap` (UnityPlayer.so 26139947
//! 0x1f90f10) and `Sq::AABBPruner::overlap` (SqAABBPruner.cpp) switch on the query's geometry. A capsule's radius and
//! a box's extents are grown by `SQ_PRUNER_INFLATION`, a sphere isn't; a collider's box always is (`entities::bounds`).
//! A shape the narrow phase calls touching is reported only if its box passes.

use super::entities::bounds;
use super::obb_test::ObbTest;
use crate::math::physx::{basis_vector0, mat33_padded};
use crate::math::px_bounds::PRUNER_INFLATION;
use crate::math::px_query::{center_extents, splat};
use crate::math::{Aabb, Quat, Vec3, v3};
use crate::mesh::convex_query::Moved;
use crate::pruner_aabb::RayTest;
use crate::shape::{Collider, Volume};

pub(crate) enum NodeTest {
    /// A trigger's simulation overlap: no query, so the volume's own AABB.
    Bounds(Aabb),
    Sphere { center: Vec3, radius2: f32 },
    /// `CapsuleAABBTest`: the axis as a ray against the node grown by the radius.
    Capsule(RayTest),
    /// `AABBAABBTest`: a box whose `|q.w|` is at least 0.999999.
    Aligned { center: Vec3, half: Vec3 },
    Obb(ObbTest),
}

/// `ShapeData::isOBB`.
fn turned(q: Quat) -> bool {
    q.w.abs() < 0.999999
}

impl NodeTest {
    pub(crate) fn query(volume: &Volume) -> NodeTest {
        if let Volume::Sphere { center, radius } = volume {
            return NodeTest::Sphere { center: *center, radius2: radius * radius };
        }
        match Moved::of(volume) {
            Moved::Capsule { center, rotation, half, radius } => {
                let end = center - basis_vector0(rotation) * half;
                let dir = if turned(rotation) { mat33_padded(rotation)[0] } else { v3(1.0, 0.0, 0.0) };
                let grown = radius * PRUNER_INFLATION;
                NodeTest::Capsule(RayTest::new([end.x, end.y, end.z], [dir.x, dir.y, dir.z], half * 2.0, [grown; 3], true))
            }
            Moved::Box { center, rotation, half } => {
                let grown = half * PRUNER_INFLATION;
                if turned(rotation) {
                    return NodeTest::Obb(ObbTest::new(center, mat33_padded(rotation), grown));
                }
                let (center, half) = center_extents(center - grown, center + grown);
                NodeTest::Aligned { center, half }
            }
        }
    }

    pub(crate) fn bounds(volume: &Volume) -> NodeTest {
        NodeTest::Bounds(volume.aabb())
    }

    /// A box round every collider [`NodeTest::admits`] can let through for `volume`.
    pub(crate) fn lookup(&self, volume: &Volume) -> Aabb {
        match self {
            NodeTest::Bounds(query) => *query,
            _ => volume.query_box(),
        }
    }

    pub(super) fn meets(&self, node: &Aabb) -> bool {
        match self {
            NodeTest::Bounds(query) => node.intersects(query),
            NodeTest::Sphere { center, radius2 } => sphere_meets(*center, *radius2, node),
            NodeTest::Capsule(axis) => axis.check_box(&(*node).into()),
            NodeTest::Aligned { center, half } => {
                let (c, e) = center_extents(node.min, node.max);
                let (apart, reach) = ((c - *center).abs(), *half + e);
                reach.x >= apart.x && reach.y >= apart.y && reach.z >= apart.z
            }
            NodeTest::Obb(obb) => {
                let (c, e) = center_extents(node.min, node.max);
                obb.meets(c, e)
            }
        }
    }

    /// Whether a collider no dumped node stands for passes the test on the box it would have.
    pub(crate) fn admits(&self, c: &Collider) -> bool {
        if matches!(self, NodeTest::Bounds(_)) {
            return true;
        }
        let ((lo, hi), _) = bounds(c, &c.geom.aabb());
        self.meets(&Aabb { min: v3(lo[0], lo[1], lo[2]), max: v3(hi[0], hi[1], hi[2]) })
    }
}

impl Volume {
    /// The AABB grown past what a query's coarse step reaches.
    pub(crate) fn query_box(&self) -> Aabb {
        let b = self.aabb();
        let e = (b.max - b.min) * (0.5 * (PRUNER_INFLATION - 1.0));
        Aabb { min: b.min - e, max: b.max + e }
    }
}

/// `Gu::SphereAABBTest`: a sphere touching a flat mesh can fail it by its rounding, and is then not reported.
fn sphere_meets(center: Vec3, radius2: f32, b: &Aabb) -> bool {
    let (offset, e) = (center - (b.min + b.max) * 0.5, (b.max - b.min) * 0.5);
    let d = offset - offset.min(e).max(splat(0.0) - e);
    d.y * d.y + (d.x * d.x + d.z * d.z) <= radius2
}
