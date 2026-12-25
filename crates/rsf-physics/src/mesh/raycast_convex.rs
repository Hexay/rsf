//! `raycast_convexMesh` (PhysX 4.1 GuRaycastTests.cpp): the ray clipped in vertex space against the hull's planes.
//! Oracle: tools/unity-native `cr` lines, UnityPlayer.so's own (`shape::hull_tests`).

use super::TriMesh;
use super::frame::Skew;
use super::raycast::MeshHit;
use super::sweep_tri::normalize;
use crate::math::physx::{quat_normalized_seq, rotate};
use crate::math::{Quat, Vec3};

/// Below this slope a ray runs along the plane.
const PARALLEL: f32 = 1e-7;

/// The convex `MeshCollider`'s hit nearer than `max_distance`; `None` from inside, which Unity does not report.
/// `triangle` is the plane's index.
pub fn raycast_convex(mesh: &TriMesh, position: Vec3, rotation: Quat, scale: Vec3, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<MeshHit> {
    let planes = mesh.hull_planes();
    let q = quat_normalized_seq(rotation);
    let skew = Skew::new(position, q, scale);
    let (o, d) = (skew.point(origin), skew.dir(direction));
    let (mut entry, mut exit, mut face, mut inside) = (-f32::MAX, f32::MAX, None, true);
    for (i, plane) in planes.iter().enumerate() {
        let height = plane.n.dot(o) + plane.d;
        let slope = plane.n.dot(d);
        let along = -height / slope;
        inside &= height <= 0.0;
        if slope > PARALLEL {
            exit = if exit < along { exit } else { along };
        } else if slope < -PARALLEL {
            if along > entry {
                (entry, face) = (along, Some(i));
            }
        } else if height > 0.0 {
            return None;
        }
    }
    let face = face.filter(|_| !inside && entry < exit && entry > 0.0 && entry < max_distance - 1e-5)?;
    let mut normal = skew.world_normal(planes[face].n);
    normalize(&mut normal);
    Some(MeshHit {
        distance: entry,
        point: rotate(q, (o + d * entry).mul_elem(scale)) + position,
        triangle: face as u32,
        normal,
    })
}
