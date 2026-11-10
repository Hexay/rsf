//! A library part's world geometry under a placement's root transform.

use std::sync::Arc;

use super::{Part, PartShape, Trs};
use crate::math::lossy::lossy_scale;
use crate::math::unity::{mul_hierarchy, transform_point_native};
use crate::math::{Quat, Vec3, physx, quat};
use crate::mesh::TriMesh;
use crate::narrow::gjk::Obb;
use crate::shape::Geom;

/// World position and rotation of `part` under `root`: the chain composed child-upward, as
/// Transform.position / .rotation walk the hierarchy natively.
fn pose(part: &Part, root: &Trs) -> (Vec<Trs>, Vec3, Quat) {
    let levels: Vec<Trs> = std::iter::once(*root).chain(part.chain.iter().copied()).collect();
    let (mut p, mut q) = (Vec3::ZERO, Quat::IDENTITY);
    for (k, level) in levels.iter().enumerate().rev() {
        if k == levels.len() - 1 {
            (p, q) = (level.position, level.rotation);
        } else {
            p = transform_point_native(level.rotation, level.position, level.scale, p);
            q = mul_hierarchy(level.rotation, q);
        }
    }
    (levels, p, q)
}

/// `Transform.lossyScale` of `part` under `root`.
pub(super) fn engine_scale(part: &Part, root: &Trs) -> Vec3 {
    transform(part, root).2
}

/// The collider GameObject's world position, rotation and `lossyScale` under `root`.
pub(super) fn transform(part: &Part, root: &Trs) -> (Vec3, Quat, Vec3) {
    let (levels, p, q) = pose(part, root);
    (p, q, lossy_scale(levels.iter().map(|l| (l.rotation, l.scale)), q))
}

/// `part` placed under `root`; `primitive` overrides a primitive's scale (default: the product of
/// the chain's scales; a capsule's: the engine lossyScale). Capsules sit on PhysX's pose (PHYSICS.md
/// § Sphere sweeps). `None` for a mesh index outside `meshes`.
pub(super) fn place(meshes: &[Arc<TriMesh>], part: &Part, root: &Trs, primitive: Option<Vec3>) -> Option<Geom> {
    let (levels, p, q) = pose(part, root);
    // Primitives keep the product of scales: the engine value made 7 regress entries' probes worse.
    let lossy = primitive.unwrap_or_else(|| levels.iter().fold(Vec3::ONE, |s, l| s.mul_elem(l.scale)));
    let offset = |center: Vec3| p + q.rotate(center.mul_elem(lossy));
    let s = lossy.abs();
    Some(match part.shape {
        PartShape::Box { center, size } => Geom::Box(Obb {
            center: offset(center),
            rotation: q,
            half: size.mul_elem(s) * 0.5,
        }),
        PartShape::Sphere { center, radius } => Geom::Sphere {
            center: offset(center),
            radius: radius * s.max_element(),
        },
        PartShape::Capsule {
            center,
            radius,
            height,
            direction,
        } => {
            // PhysX capsules lie along local X; Unity turns Y / Z onto it with a 90° shape rotation.
            let s = primitive.unwrap_or_else(|| lossy_scale(levels.iter().map(|l| (l.rotation, l.scale)), q)).abs();
            let h = std::f32::consts::FRAC_1_SQRT_2;
            let (turn, along, across) = match direction {
                0 => (None, s.x, s.y.max(s.z)),
                1 => (Some(quat(0.0, 0.0, h, h)), s.y, s.x.max(s.z)),
                _ => (Some(quat(0.0, -h, 0.0, h)), s.z, s.x.max(s.y)),
            };
            let r = radius * across;
            let half = (height * along * 0.5 - r).max(0.0);
            let shape_q = physx::quat_normalized(q);
            let axis = physx::basis_vector0(turn.map_or(shape_q, |t| shape_q.mul_native(t)));
            let (c, a) = (offset(center), axis * half);
            Geom::Capsule {
                a: c - a,
                b: c + a,
                radius: r,
                physx: true,
            }
        }
        PartShape::Mesh { mesh, convex } => Geom::Mesh {
            mesh: meshes.get(mesh as usize)?.clone(),
            position: p,
            rotation: q,
            scale: lossy_scale(levels.iter().map(|l| (l.rotation, l.scale)), q),
            convex,
        },
    })
}
