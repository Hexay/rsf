//! A library part's world geometry under a placement's root transform.

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;

use std::sync::Arc;

use super::{Part, PartShape, Trs};
use crate::math::lossy::lossy_scale;
use crate::math::unity::{local_in_body, mul_hierarchy, scale_mul_quat, transform_point_native};
use crate::math::px_bounds::PxShape;
use crate::math::{Quat, Vec3, physx, quat};
use crate::mesh::TriMesh;
use crate::narrow::gjk::Obb;
use crate::shape::{Geom, PxSegment};

/// World position and rotation of `part` under `root`: the chain composed child-upward, as
/// Transform.position / .rotation walk the hierarchy natively.
pub(super) fn pose(chain: &[Trs], root: &Trs) -> (Vec<Trs>, Vec3, Quat) {
    let levels: Vec<Trs> = std::iter::once(*root).chain(chain.iter().copied()).collect();
    let (mut p, mut q) = (Vec3::ZERO, Quat::IDENTITY);
    for (k, level) in levels.iter().enumerate().rev() {
        if k == levels.len() - 1 {
            (p, q) = (level.position, level.rotation);
        } else {
            p = transform_point_native(level.rotation, level.position, level.scale, p);
            q = mul_hierarchy(level.rotation, scale_mul_quat(level.scale, q));
        }
    }
    (levels, p, q)
}

/// `pose` for a collider under a Rigidbody on the root: the actor (`root`, rotation normalised by
/// `setGlobalPose`) times the shape's local pose, its position Unity-rounded through world space
/// (`unity::local_in_body`, at the pose the shapes were created at), composed as
/// `PxTransform::transform`. A `moved` body's shapes were created at the origin.
fn body_pose(part: &Part, root: &Trs, moved: bool) -> (Vec3, Quat) {
    let frame = Trs { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: root.scale };
    let (_, lp, lq) = pose(&part.chain, &frame);
    let lp = if moved { lp } else { local_in_body(root.position, root.rotation, lp) };
    let aq = physx::quat_normalized(root.rotation);
    (physx::rotate(aq, lp) + root.position, aq.mul_native(lq))
}

impl super::ColliderLibrary {
    /// `instantiate_stage` for an entity whose root GameObject carries a Rigidbody: child
    /// colliders are compound shapes on its actor (`body_pose`).
    #[allow(clippy::too_many_arguments)]
    pub fn instantiate_body(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3, owner: crate::Owner, stage: usize, out: &mut Vec<crate::Collider>) {
        self.instantiate_parts(id, position, rotation, scale, (owner, Some(Form::Body)), stage, out, None);
    }

    /// `instantiate_body` for a body created at the origin and moved since (a triggered event's
    /// entity: `CreateEntity` at zero, then `TriggeredEventSpawn` places it).
    #[allow(clippy::too_many_arguments)]
    pub fn instantiate_moved_body(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3, owner: crate::Owner, stage: usize, out: &mut Vec<crate::Collider>) {
        self.instantiate_parts(id, position, rotation, scale, (owner, Some(Form::MovedBody)), stage, out, None);
    }
}

/// `Transform.position` of the GameObject at `chain` under `root`.
pub(super) fn chain_position(chain: &[Trs], root: &Trs) -> Vec3 {
    pose(chain, root).1
}

impl Trs {
    /// `Transform.position` / `.rotation` in the prefab root's space of the GameObject at `chain`.
    pub fn chain_pose(chain: &[Trs]) -> (Vec3, Quat) {
        let root = Trs { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE };
        let (_, p, q) = pose(chain, &root);
        (p, q)
    }
}

impl Part {
    /// Its GameObject's `Transform.position`, `.rotation` and `.lossyScale` under `root`.
    pub fn world_transform(&self, root: &Trs) -> (Vec3, Quat, Vec3) {
        transform(self, root)
    }

    /// A part of no library, its mesh (made at run time) in `meshes`, under `root` as an entity's collider.
    pub fn collider(&self, meshes: &[Arc<TriMesh>], root: &Trs, owner: crate::Owner) -> Option<crate::Collider> {
        let (geom, px) = entity(meshes, self, root, None)?;
        Some(crate::Collider { geom, layer: self.layer, owner, px })
    }

    /// [`Self::collider`]'s placement for PhysX.
    pub fn placed(&self, meshes: &[Arc<TriMesh>], root: &Trs) -> Option<super::PlacedPart<'_>> {
        let geom = place(meshes, self, root, None, Form::Static)?;
        let (position, rotation, lossy) = transform(self, root);
        Some(super::PlacedPart { position, rotation, lossy, part: self, material: None, geom })
    }
}

impl super::ColliderLibrary {
    /// `place::px_shape` of one part under `root`.
    pub fn part_px_shape(&self, part: &Part, root: &Trs, primitive: Option<Vec3>) -> Option<PxShape> {
        px_shape(&self.meshes, part, root, primitive)
    }

    /// An entity's part under `root` as a collider (`place_part`, its `px_shape`).
    pub fn place_collider(&self, part: &Part, root: &Trs, primitive: Option<Vec3>, owner: crate::Owner) -> Option<crate::Collider> {
        let (geom, px) = entity(&self.meshes, part, root, primitive)?;
        Some(crate::Collider { geom, layer: part.layer, owner, px })
    }
}

/// An entity's part: `place` and its `px_shape`.
pub(super) fn entity(meshes: &[Arc<TriMesh>], part: &Part, root: &Trs, primitive: Option<Vec3>) -> Option<(Geom, Option<PxShape>)> {
    let geom = place(meshes, part, root, primitive, Form::Entity)?;
    let px = match geom {
        // `place` gives these the same geometry in the static form.
        Geom::Mesh { .. } | Geom::Sphere { .. } => px_of(geom.clone(), part, root, primitive),
        _ => px_shape(meshes, part, root, primitive),
    };
    Some((geom, px))
}

/// `part`'s shape as the static pruner bounds it (PHYSICS.md § Static tree bounds): its static-actor
/// pose, a box's half extents from the engine lossyScale (`primitive` as in `place`), a mesh's cooked local
/// bounds under its lossyScale. `None` for a mesh index outside `meshes`.
pub(super) fn px_shape(meshes: &[Arc<TriMesh>], part: &Part, root: &Trs, primitive: Option<Vec3>) -> Option<PxShape> {
    px_of(place(meshes, part, root, primitive, Form::Static)?, part, root, primitive)
}

/// `px_shape` of `part` whose static-form geometry is `geom`.
fn px_of(geom: Geom, part: &Part, root: &Trs, primitive: Option<Vec3>) -> Option<PxShape> {
    Some(match (geom, part.shape) {
        (Geom::Box(o), PartShape::Box { size, .. }) => PxShape::Box {
            p: o.center,
            q: o.rotation,
            half: size.mul_elem(primitive.unwrap_or_else(|| engine_scale(part, root)).abs()) * 0.5,
        },
        (Geom::Capsule { radius, physx: Some(seg), .. }, _) => PxShape::Capsule { p: seg.center, half_axis: seg.half, radius },
        (Geom::Sphere { center, radius }, _) => PxShape::Sphere { p: center, radius },
        // TODO(exact): a convex's cooked hull (vertex limit, eTIGHT_BOUNDS); its source mesh's bounds stand in
        (Geom::Mesh { mesh, position, rotation, scale, convex: true }, _) => {
            PxShape::TightConvex { p: position, q: physx::quat_normalized_seq(rotation), scale, hull: mesh }
        }
        (Geom::Mesh { mesh, position, rotation, scale, .. }, _) => {
            PxShape::Mesh { p: position, q: physx::quat_normalized_seq(rotation), scale, local: mesh.local_bounds() }
        }
        _ => return None,
    })
}

/// A static CapsuleCollider's segment half axis: its actor carries the whole pose (the shape's local pose
/// is the identity), the GameObject's rotation `q` turned onto PhysX's X axis and normalised, times the
/// half height (PHYSICS.md § Sphere sweeps, capsules).
pub fn static_capsule_axis(q: Quat, direction: u8, half: f32) -> Vec3 {
    let h = std::f32::consts::FRAC_1_SQRT_2;
    let turn = match direction {
        0 => None,
        1 => Some(quat(0.0, 0.0, -h, h)),
        _ => Some(quat(0.0, h, 0.0, h)),
    };
    let aq = physx::quat_normalized_seq(turn.map_or(q, |t| q.mul_native(t)));
    physx::basis_vector0(aq) * half.max(5e-6)
}

/// `Transform.lossyScale` of `part` under `root`.
pub(super) fn engine_scale(part: &Part, root: &Trs) -> Vec3 {
    transform(part, root).2
}

/// The collider GameObject's world position, rotation and `lossyScale` under `root`.
pub(super) fn transform(part: &Part, root: &Trs) -> (Vec3, Quat, Vec3) {
    let (levels, p, q) = pose(&part.chain, root);
    (p, q, lossy_scale(levels.iter().map(|l| (l.rotation, l.scale)), q))
}

/// `TransformPoint(center)` of `part`'s GameObject under `root`: the centre as one more child level.
fn centre_point(part: &Part, root: &Trs, center: Vec3) -> Vec3 {
    let mut chain = part.chain.clone();
    chain.push(Trs { position: center, rotation: Quat::IDENTITY, scale: Vec3::ONE });
    pose(&chain, root).1
}

/// How a part's actor got its pose (capsules differ, PHYSICS.md § Sphere sweeps, capsules).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    /// A map static (owner 0).
    Static,
    /// The root carries a Rigidbody (`body_pose`).
    Body,
    /// `Body`, its shapes created at the origin.
    MovedBody,
    /// An entity's collider, also when a caller re-poses it (`place_part`: gun nodes).
    Entity,
}

/// `part` placed under `root`; `primitive` overrides a primitive's scale (default: the product of
/// the chain's scales; a capsule's: the engine lossyScale). Capsules sit on PhysX's pose (PHYSICS.md
/// § Sphere sweeps). `None` for a mesh index outside `meshes`.
pub(super) fn place(meshes: &[Arc<TriMesh>], part: &Part, root: &Trs, primitive: Option<Vec3>, form: Form) -> Option<Geom> {
    let (levels, p, engine_q) = pose(&part.chain, root);
    let body = matches!(form, Form::Body | Form::MovedBody) && !part.chain.is_empty();
    let (p, q) = if body { body_pose(part, root, form == Form::MovedBody) } else { (p, engine_q) };
    // Primitives keep the product of scales: the engine value made 7 regress entries' probes worse.
    let lossy = primitive.unwrap_or_else(|| levels.iter().fold(Vec3::ONE, |s, l| s.mul_elem(l.scale)));
    let offset = |center: Vec3| p + q.rotate(center.mul_elem(lossy));
    let s = lossy.abs();
    Some(match part.shape {
        // A static box's actor carries the whole pose, as a static capsule's (PHYSICS.md § Sphere sweeps).
        PartShape::Box { center, size } if form == Form::Static =>Geom::Box(Obb {
            center: centre_point(part, root, center),
            rotation: physx::quat_normalized_seq(q),
            half: size.mul_elem(s) * 0.5,
        }),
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
            // PhysX capsules lie along local X; Unity turns Y / Z onto it with a 90° rotation.
            let s = primitive.unwrap_or_else(|| lossy_scale(levels.iter().map(|l| (l.rotation, l.scale)), engine_q)).abs();
            let h = std::f32::consts::FRAC_1_SQRT_2;
            let (along, across) = match direction {
                0 => (s.x, s.y.max(s.z)),
                1 => (s.y, s.x.max(s.z)),
                _ => (s.z, s.x.max(s.y)),
            };
            let r = radius * across;
            let half = height * along * 0.5 - r;
            // Entity: the guns' tubes tie and match vanilla's anchor snap only in this form (PHYSICS.md
            // § Sphere sweeps, capsules).
            let seg = if form != Form::Static {
                let turn = match direction {
                    0 => None,
                    1 => Some(quat(0.0, 0.0, h, h)),
                    _ => Some(quat(0.0, -h, 0.0, h)),
                };
                let shape_q = physx::quat_normalized(q);
                let axis = physx::basis_vector0(turn.map_or(shape_q, |t| shape_q.mul_native(t)));
                PxSegment { center: offset(center), half: -(axis * half.max(0.0)) }
            } else {
                PxSegment { center: centre_point(part, root, center), half: static_capsule_axis(q, direction, half) }
            };
            let (a, b) = seg.ends();
            Geom::Capsule { a, b, radius: r, physx: Some(seg) }
        }
        PartShape::Mesh { mesh, convex } => Geom::Mesh {
            mesh: meshes.get(mesh as usize)?.clone(),
            position: p,
            rotation: q,
            scale: lossy_scale(levels.iter().map(|l| (l.rotation, l.scale)), engine_q),
            convex,
        },
    })
}
