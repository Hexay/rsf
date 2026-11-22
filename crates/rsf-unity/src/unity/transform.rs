//! A Transform hierarchy as UnityPlayer.so composes it (`TransformHierarchy`, SIMD): chains are
//! slices of local poses, root first. `world_rotation` applies negative scales' sign flips; the
//! other walks assume positive scales.

pub use rsf_physics::math::unity::mul_hierarchy as mul;
use rsf_physics::math::unity::{normalize_on_store, rotate_native, scale_mul_quat};
use rsf_physics::{Quat, Vec3, v3};

/// One node's stored local pose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Local {
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

/// The rotation a Transform keeps after `rotation`/`localRotation` is assigned.
pub fn store(q: Quat) -> Quat {
    normalize_on_store(q)
}

/// port: Transform.get_rotation — of the chain's last node (identity for an empty chain). Child-upward:
/// vanilla's mortar pitch (8 levels) and FirePoint (9) poses match it, not root-down.
pub fn world_rotation(chain: &[Local]) -> Quat {
    let Some((node, ancestors)) = chain.split_last() else { return Quat::IDENTITY };
    ancestors.iter().rev().fold(node.rotation, |q, a| mul(a.rotation, scale_mul_quat(a.scale, q)))
}

/// port: Transform.get_position — of the chain's last node (zero for an empty chain).
pub fn world_position(chain: &[Local]) -> Vec3 {
    let Some((node, ancestors)) = chain.split_last() else { return Vec3::ZERO };
    ancestors.iter().rev().fold(node.position, |p, a| {
        let r = rotate_native(a.rotation, p.mul_elem(a.scale));
        v3(r.x + a.position.x, r.y + a.position.y, r.z + a.position.z)
    })
}

/// port: Transform.set_rotation — `rotation = q` on the chain's last node: the local rotation it stores — `q` unwound
/// by each ancestor's inverse, root first (vanilla's mortar pitch writes, hunt-12 s4; inverting
/// the composed parent rotation instead is an ulp off).
pub fn local_for_world(chain: &[Local], q: Quat) -> Quat {
    let ancestors = &chain[..chain.len() - 1];
    store(ancestors.iter().fold(q, |q, a| mul(a.rotation.conjugate(), q)))
}

/// port: Transform.InverseTransformDirection(Vector3) — on the chain's last node.
pub fn inverse_transform_direction(chain: &[Local], v: Vec3) -> Vec3 {
    chain.iter().fold(v, |v, n| rotate_native(n.rotation.conjugate(), v))
}

/// port: Transform.InverseTransformPoint(Vector3) — on the chain's last node [inferred: per level as
/// `inverse_transform_direction`; not in the oracle].
pub fn inverse_transform_point(chain: &[Local], p: Vec3) -> Vec3 {
    chain.iter().fold(p, |p, n| {
        let r = rotate_native(n.rotation.conjugate(), p - n.position);
        v3(r.x / n.scale.x, r.y / n.scale.y, r.z / n.scale.z)
    })
}

/// port: Transform.TransformDirection(Vector3) — on the chain's last node.
pub fn transform_direction(chain: &[Local], v: Vec3) -> Vec3 {
    chain.iter().rev().fold(v, |v, n| rotate_native(n.rotation, v))
}

/// port: Transform.TransformPoint(Vector3) — on the chain's last node [inferred: the per-level step of
/// `world_position`; not in the oracle — checked by the planner's probe pairs instead].
pub fn transform_point(chain: &[Local], p: Vec3) -> Vec3 {
    chain.iter().rev().fold(p, |p, n| {
        let r = rotate_native(n.rotation, p.mul_elem(n.scale));
        v3(r.x + n.position.x, r.y + n.position.y, r.z + n.position.z)
    })
}

/// `UnityEngine.Space`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space {
    World,
    /// `Space.Self`
    Local,
}

/// port: Transform.Rotate(Vector3,float,Space) — on the chain's last node; its new localRotation.
/// `RotateAroundInternal` premultiplies the world rotation and stores it as `rotation = …`, one
/// normalize at the end (UnityPlayer.so 0xd1afa0).
pub fn rotate(chain: &[Local], axis: Vec3, degrees: f32, space: Space) -> Quat {
    let axis = if space == Space::Local { transform_direction(chain, axis) } else { axis };
    let rad = degrees * (std::f32::consts::PI / 180.0);
    let world = mul(rsf_physics::math::unity::rotate_around_quat(axis, rad), world_rotation(chain));
    if chain.len() == 1 { store(world) } else { local_for_world(chain, world) }
}

/// A root (or child) with a stored rotation, at `position`, scale one.
pub fn local(position: Vec3, rotation: Quat) -> Local {
    Local { position, rotation: store(rotation), scale: Vec3::ONE }
}
