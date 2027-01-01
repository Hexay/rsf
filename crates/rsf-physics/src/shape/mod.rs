//! World-space collider geometry and the per-collider narrowphase: ray, sphere sweep, overlap.

pub(crate) mod capsule_sweep;
mod closest;
#[cfg(test)]
mod hull_tests;
mod pair;
mod posed_mesh;
mod sphere_quick;
pub(crate) mod sweep_box;

use std::sync::Arc;

use posed_mesh::{Hull, mesh_candidates};

use crate::layers::Layer;
use crate::math::physx;
use crate::math::px_bounds::PxShape;
use crate::math::{Aabb, Quat, Vec3};
use crate::mesh::convex_query::Moved;
use crate::mesh::{TriMesh, overlap_sphere, raycast_convex, raycast_physx_sided, sweep_sphere_scene};
use crate::narrow::cast::{ray_capsule, ray_obb, ray_sphere};
use crate::narrow::gjk::{Obb, Support, distance};
use crate::narrow::obb_obb::intersect;
use crate::narrow::sphere_box::sweep_sphere_box_scene;
use crate::narrow::sphere_capsule::sweep_sphere_capsule_scene;

/// A collider's geometry, already in world space. Meshes keep their pose so the PhysX-exact
/// raycast can run in vertex space.
#[derive(Clone, Debug)]
pub enum Geom {
    Box(Obb),
    Sphere {
        center: Vec3,
        radius: f32,
    },
    /// `physx`: PhysX's shape pose (`library::place`; `a`, `b` = its `p0`, `p1`), so sphere sweeps
    /// take PhysX's scene sweep; hand-built capsules (players, a gun's rider) keep the analytic one.
    Capsule {
        a: Vec3,
        b: Vec3,
        radius: f32,
        physx: Option<PxSegment>,
    },
    /// `scale` is the `PxMeshScale` (`lossyScale`); `convex` is `MeshCollider.convex`.
    Mesh {
        mesh: Arc<TriMesh>,
        position: Vec3,
        rotation: Quat,
        scale: Vec3,
        convex: bool,
    },
}

/// A capsule's PhysX shape pose: `pose.p` and `getCapsuleHalfHeightVector` (`basis0 · halfHeight`);
/// `getCapsuleSegment`'s ends are `center ± half`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PxSegment {
    pub center: Vec3,
    pub half: Vec3,
}

impl PxSegment {
    pub fn ends(self) -> (Vec3, Vec3) {
        (self.center + self.half, self.center - self.half)
    }
}

/// Who a collider belongs to: an entity id for server entities, `0` for world geometry.
pub type Owner = u64;

#[derive(Clone, Debug)]
pub struct Collider {
    pub geom: Geom,
    pub layer: Layer,
    pub owner: Owner,
    /// The shape as the static pruner bounds it (`ColliderLibrary::part_px_shape`); `None`: `geom`'s AABB.
    pub px: Option<PxShape>,
}

/// A query volume for overlaps: a convex core plus a radius.
#[derive(Clone, Copy, Debug)]
pub enum Volume {
    Sphere { center: Vec3, radius: f32 },
    Capsule { a: Vec3, b: Vec3, radius: f32 },
    Box(Obb),
}

/// A narrowphase hit: parameter, contact point, outward normal, triangle (meshes) or `u32::MAX`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShapeHit {
    pub t: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub feature: u32,
}

impl Volume {
    /// Separation from a convex core; `<= 0` is an overlap.
    pub(crate) fn separation(&self, other: &dyn Support) -> f32 {
        match self {
            Volume::Sphere { center, radius } => distance(center, other).0 - radius,
            Volume::Capsule { a, b, radius } => distance(&[*a, *b], other).0 - radius,
            Volume::Box(obb) => distance(obb, other).0,
        }
    }

    pub fn aabb(&self) -> Aabb {
        match self {
            Volume::Sphere { center, radius } => {
                Aabb::from_center_half(*center, Vec3::ONE * *radius)
            }
            Volume::Capsule { a, b, radius } => Aabb::of_points([*a, *b]).expand(*radius),
            Volume::Box(obb) => obb_aabb(obb),
        }
    }
}

fn obb_aabb(obb: &Obb) -> Aabb {
    let [ax, ay, az] = obb.axes();
    let e = (ax * obb.half.x).abs() + (ay * obb.half.y).abs() + (az * obb.half.z).abs();
    Aabb::from_center_half(obb.center, e)
}

impl Geom {
    pub fn aabb(&self) -> Aabb {
        match self {
            Geom::Box(obb) => obb_aabb(obb),
            Geom::Sphere { center, radius } => Aabb::from_center_half(*center, Vec3::ONE * *radius),
            Geom::Capsule { a, b, radius, .. } => Aabb::of_points([*a, *b]).expand(*radius),
            Geom::Mesh {
                mesh,
                position,
                rotation,
                scale,
                ..
            } => {
                let b = mesh.local_bounds();
                let q = physx::quat_normalized_seq(*rotation);
                Aabb::of_points((0..8).map(|i| {
                    let corner = Vec3 {
                        x: if i & 1 == 0 { b.min.x } else { b.max.x },
                        y: if i & 2 == 0 { b.min.y } else { b.max.y },
                        z: if i & 4 == 0 { b.min.z } else { b.max.z },
                    };
                    physx::rotate(q, corner.mul_elem(*scale)) + *position
                }))
                .expand(1e-4)
            }
        }
    }

    /// A ray with unit `dir`, hits strictly inside `max`; none when starting inside a solid.
    /// `backfaces` reaches non-convex meshes only (`eMESH_BOTH_SIDES`).
    pub(crate) fn raycast(&self, origin: Vec3, dir: Vec3, max: f32, backfaces: bool) -> Option<ShapeHit> {
        let simple = |(t, normal): (f32, Vec3)| ShapeHit {
            t,
            point: origin + dir * t,
            normal,
            feature: u32::MAX,
        };
        match self {
            Geom::Box(obb) => ray_obb(origin, dir, max, obb).map(|(t, normal, point)| ShapeHit { t, point, normal, feature: u32::MAX }),
            Geom::Sphere { center, radius } => {
                ray_sphere(origin, dir, max, *center, *radius).map(simple)
            }
            Geom::Capsule { a, b, radius, .. } => {
                ray_capsule(origin, dir, max, *a, *b, *radius).map(simple)
            }
            Geom::Mesh {
                mesh,
                position,
                rotation,
                scale,
                convex: false,
            } => raycast_physx_sided(mesh, *position, *rotation, *scale, origin, dir, max, backfaces).map(|h| {
                ShapeHit {
                    t: h.distance,
                    point: h.point,
                    normal: h.normal,
                    feature: h.triangle,
                }
            }),
            Geom::Mesh {
                mesh,
                position,
                rotation,
                scale,
                convex: true,
            } => raycast_convex(mesh, *position, *rotation, *scale, origin, dir, max).map(|h| ShapeHit {
                t: h.distance,
                point: h.point,
                normal: h.normal,
                feature: u32::MAX,
            }),
        }
    }

    /// `sweep_sphere` as `(distance, point, normal)`, for oracles outside the crate.
    pub fn sweep_sphere_hit(&self, radius: f32, origin: Vec3, dir: Vec3, max: f32) -> Option<(f32, Vec3, Vec3)> {
        self.sweep_sphere(radius, origin, dir, max).map(|h| (h.t, h.point, h.normal))
    }

    /// A sphere of `radius` swept along unit `dir`; `point` is the contact on this collider.
    pub(crate) fn sweep_sphere(
        &self,
        radius: f32,
        origin: Vec3,
        dir: Vec3,
        max: f32,
    ) -> Option<ShapeHit> {
        let contact = |(t, normal): (f32, Vec3)| ShapeHit {
            t,
            point: origin + dir * t - normal * radius,
            normal,
            feature: u32::MAX,
        };
        match self {
            Geom::Sphere { center, radius: r } => {
                ray_sphere(origin, dir, max, *center, r + radius).map(contact)
            }
            Geom::Capsule { radius: r, physx: Some(seg), .. } => {
                sweep_sphere_capsule_scene(origin, radius, dir, max, *seg, *r).map(|(t, point, normal)| ShapeHit {
                    t,
                    point,
                    normal,
                    feature: u32::MAX,
                })
            }
            Geom::Capsule { a, b, radius: r, physx: None } => {
                ray_capsule(origin, dir, max, *a, *b, r + radius).map(contact)
            }
            Geom::Box(obb) => sweep_sphere_box_scene(origin, radius, dir, max, obb.center, obb.rotation, obb.half).map(|(t, point, normal)| ShapeHit {
                t,
                point,
                normal,
                feature: u32::MAX,
            }),
            Geom::Mesh { mesh, position, rotation, scale, convex: true } => {
                if let Some(hull) = self.cooked_hull() {
                    return hull.sweep_hit(&Moved::sphere(origin, radius), dir, max);
                }
                let hull = Hull { mesh, position: *position, rotation: *rotation, scale: *scale };
                hull.sweep_sphere(radius, origin, dir, max).map(contact)
            }
            Geom::Mesh {
                mesh,
                position,
                rotation,
                scale,
                convex: false,
            } => sweep_sphere_scene(mesh, *position, *rotation, *scale, origin, radius, dir, max).map(|h| ShapeHit {
                t: h.distance,
                point: h.point,
                normal: h.normal,
                feature: h.triangle,
            }),
        }
    }

    pub fn overlaps(&self, volume: &Volume) -> bool {
        if let (Volume::Box(query), Geom::Box(own)) = (volume, self) {
            return intersect(query, own);
        }
        if let Some(hull) = self.cooked_hull() {
            return hull.overlaps(&Moved::of(volume));
        }
        if let Volume::Sphere { center, radius } = volume {
            if let Geom::Mesh { mesh, position, rotation, scale, convex: false } = self {
                return overlap_sphere(mesh, *position, *rotation, *scale, *center, *radius);
            }
            if let Some(hit) = sphere_quick::decide(self, *center, *radius) {
                return hit;
            }
        }
        self.overlaps_gjk(volume)
    }

    pub(crate) fn overlaps_gjk(&self, volume: &Volume) -> bool {
        match self {
            Geom::Box(obb) => volume.separation(obb) <= 0.0,
            Geom::Sphere { center, radius } => volume.separation(center) <= *radius,
            Geom::Capsule { a, b, radius, .. } => volume.separation(&[*a, *b]) <= *radius,
            Geom::Mesh { mesh, position, rotation, scale, convex: true } => {
                volume.separation(&Hull { mesh, position: *position, rotation: *rotation, scale: *scale }) <= 0.0
            }
            Geom::Mesh { mesh, position, rotation, scale, convex: false } => {
                let mut hit = false;
                mesh_candidates(mesh, *position, *rotation, *scale, &volume.aabb(), |tri| {
                    hit = hit || volume.separation(&tri) <= 0.0;
                });
                hit
            }
        }
    }
}
