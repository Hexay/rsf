//! A library part's world geometry under a placement's root transform.

use std::sync::Arc;

use super::{Part, PartShape, Trs};
use crate::math::unity::{mul_hierarchy, transform_point_native};
use crate::math::{Quat, Vec3, v3};
use crate::mesh::TriMesh;
use crate::narrow::gjk::Obb;
use crate::shape::Geom;

/// `part` placed under `root`: its chain composed child-upward, as Transform.position / .rotation
/// walk the hierarchy natively; `None` for a mesh index outside `meshes`.
pub(super) fn place(meshes: &[Arc<TriMesh>], part: &Part, root: &Trs) -> Option<Geom> {
    let levels: Vec<&Trs> = std::iter::once(root).chain(part.chain.iter()).collect();
    let (mut p, mut q) = (Vec3::ZERO, Quat::IDENTITY);
    let mut lossy = Vec3::ONE;
    for (k, level) in levels.iter().enumerate().rev() {
        if k == levels.len() - 1 {
            (p, q) = (level.position, level.rotation);
        } else {
            p = transform_point_native(level.rotation, level.position, level.scale, p);
            q = mul_hierarchy(level.rotation, q);
        }
        // lossyScale ignores the shear a rotated child under a non-uniform parent has.
        lossy = lossy.mul_elem(level.scale);
    }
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
            let (axis, along, across) = match direction {
                0 => (v3(1.0, 0.0, 0.0), s.x, s.y.max(s.z)),
                1 => (v3(0.0, 1.0, 0.0), s.y, s.x.max(s.z)),
                _ => (v3(0.0, 0.0, 1.0), s.z, s.x.max(s.y)),
            };
            let r = radius * across;
            let half = (height * along * 0.5 - r).max(0.0);
            let (c, a) = (offset(center), q.rotate(axis) * half);
            Geom::Capsule {
                a: c - a,
                b: c + a,
                radius: r,
            }
        }
        PartShape::Mesh { mesh, convex } => Geom::Mesh {
            mesh: meshes.get(mesh as usize)?.clone(),
            position: p,
            rotation: q,
            scale: lossy,
            convex,
        },
    })
}
