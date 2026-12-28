//! A collider's shape and owner words as Unity attaches it to a Rigidbody's actor (tools/tap PxShapes.Record /
//! PxShapes.Owners layouts, `Body::shapes` / `Body::owners`). Settled against the recorded car bodies
//! (research/vehicles/car-sim.md § d2).

use super::body::normalized;
use super::shape_pose::box_local_pose;
use crate::library::Trs;
use crate::math::{Quat, Vec3, quat};

/// PxShapeFlags as recorded: eSIMULATION_SHAPE | eSCENE_QUERY_SHAPE | eVISUALIZATION, a trigger's
/// eSCENE_QUERY_SHAPE | eTRIGGER_SHAPE | eVISUALIZATION.
pub const FLAGS_SOLID: u32 = 0x0b;
pub const FLAGS_TRIGGER: u32 = 0x0e;

/// A primitive collider's own parameters (`direction` 0/1/2 = X/Y/Z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Primitive {
    Box { size: Vec3 },
    Sphere { radius: f32 },
    Capsule { radius: f32, height: f32, direction: u8 },
}

impl Primitive {
    /// The PxShapes.Owners collider kind.
    pub fn kind(&self) -> u32 {
        match self {
            Primitive::Box { .. } => 1,
            Primitive::Sphere { .. } => 2,
            Primitive::Capsule { .. } => 3,
        }
    }
}

/// The PhysX capsule's axis is its local X; Unity turns it onto `direction`.
fn direction_rotation(direction: u8) -> Quat {
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    match direction {
        1 => quat(0.0, 0.0, -H, H),
        2 => quat(0.0, H, 0.0, H),
        _ => Quat::IDENTITY,
    }
}

/// The collider's engine lossyScale: geometry scales by it, a few ulps off one under a rotated car (vector hurt-crude
/// spheres, the fuel tank's mesh scale).
fn lossy(collider: &[Trs]) -> Vec3 {
    let world_q = collider.iter().rev().fold(Quat::IDENTITY, |q, l| crate::math::unity::mul_hierarchy(l.rotation, q));
    crate::math::lossy::lossy_scale(collider.iter().map(|l| (l.rotation, l.scale)), world_q).abs()
}

/// A convex MeshCollider's shape words (PxConvexMeshGeometry): the box pose at a zero centre, eTIGHT_BOUNDS, the
/// lossyScale as PxMeshScale with an identity rotation, then `hull` (the cooked mesh's Record words from word 17).
/// [inferred: the tight flag as the two recorded fuel-tank shapes carry it; a scaled mesh as a ram's roof triangles]
pub fn convex_shape_words(trigger: bool, collider: &[Trs], hull: &[u32], body: &[Trs]) -> Result<Vec<u32>, String> {
    if body.iter().any(|l| l.scale != Vec3::ONE) {
        return Err("collider shape: non-unit transform scale not ported".into());
    }
    let (p, q) = box_local_pose(collider, Vec3::ZERO, body);
    let (q, s) = (normalized(q), lossy(collider));
    let mut w = vec![4, if trigger { FLAGS_TRIGGER } else { FLAGS_SOLID }];
    w.extend([q.x, q.y, q.z, q.w, p.x, p.y, p.z].map(f32::to_bits));
    w.push(1);
    w.extend([s.x, s.y, s.z, 0.0, 0.0, 0.0, 1.0].map(f32::to_bits));
    w.extend_from_slice(hull);
    Ok(w)
}

/// The pose Unity hands NpShape::setLocalPose for `prim` (`None`: a mesh) centred at `center`, before the
/// normalization setLocalPose applies: a real PhysX shape takes it as is (normalizing twice moves a quaternion).
pub fn local_pose(prim: Option<Primitive>, collider: &[Trs], center: Vec3, body: &[Trs]) -> (Vec3, Quat) {
    let (p, q) = box_local_pose(collider, center, body);
    match prim {
        Some(Primitive::Capsule { direction, .. }) if direction != 0 => (p, super::shape_pose::capsule_local_rotation(collider, body, direction_rotation(direction))),
        _ => (p, q),
    }
}

/// Shape words for `prim` centred at `center` in the collider's frame (`collider`: its transform chain, root first)
/// on the body whose transform chain is `body`. The collider's levels may scale (`shape_pose` carries it, as a camper
/// module's ulp-off StoragePoint or a BBQ's hood); `Err` on a scaled body level.
pub fn shape_words(prim: Primitive, trigger: bool, collider: &[Trs], center: Vec3, body: &[Trs]) -> Result<Vec<u32>, String> {
    if body.iter().any(|l| l.scale != Vec3::ONE) {
        return Err("collider shape: non-unit transform scale not ported".into());
    }
    let (p, q) = local_pose(Some(prim), collider, center, body);
    let s = lossy(collider);
    let (ty, geom) = match prim {
        Primitive::Box { size } => (3, vec![size.x * s.x * 0.5, size.y * s.y * 0.5, size.z * s.z * 0.5]),
        Primitive::Sphere { radius } => (0, vec![radius * s.x.max(s.y).max(s.z)]),
        Primitive::Capsule { radius, height, direction } => {
            let (along, across) = match direction {
                0 => (s.x, s.y.max(s.z)),
                1 => (s.y, s.x.max(s.z)),
                _ => (s.z, s.x.max(s.y)),
            };
            let r = radius * across;
            // a capsule no taller than wide keeps this half height (tap CarShapesTap, a ram's detailed wheels: 36a7c5ac)
            (2, vec![r, (height * along * 0.5 - r).max(5e-6)])
        }
    };
    let q = normalized(q);
    let mut w = vec![ty, if trigger { FLAGS_TRIGGER } else { FLAGS_SOLID }];
    w.extend([q.x, q.y, q.z, q.w, p.x, p.y, p.z].map(f32::to_bits));
    w.extend(geom.into_iter().map(f32::to_bits));
    Ok(w)
}

/// Owner words: entity (lo, hi), kind, center, the levels below the owner, then each holding conditional of the
/// owning module with the collider's order under it.
pub fn owner_words(entity: u64, kind: u32, center: Vec3, levels: &[Trs], conditionals: &[(u32, u32)]) -> Vec<u32> {
    let mut w = vec![entity as u32, (entity >> 32) as u32, kind, center.x.to_bits(), center.y.to_bits(), center.z.to_bits(), levels.len() as u32];
    for l in levels {
        w.extend([l.position.x, l.position.y, l.position.z, l.rotation.x, l.rotation.y, l.rotation.z, l.rotation.w, l.scale.x, l.scale.y, l.scale.z].map(f32::to_bits));
    }
    w.push(conditionals.len() as u32);
    for &(k, order) in conditionals {
        w.extend([k, order]);
    }
    w
}
