//! A Transform hierarchy as UnityPlayer.so composes it (`TransformHierarchy`, SIMD): chains are
//! slices of local poses, root first. Ports assume positive scales (the per-level sign flips for
//! negative scale are not ported).

use rsf_physics::math::unity::{normalize_on_store, rotate_native};
use rsf_physics::{Quat, Vec3, quat, v3};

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

/// The hierarchy's quaternion product `a * b` (its own SIMD operation order).
pub fn mul(a: Quat, b: Quat) -> Quat {
    quat(
        -(((b.y * a.z - b.z * a.y) - b.x * a.w) - b.w * a.x),
        -(((b.z * a.x - b.x * a.z) - b.y * a.w) - b.w * a.y),
        -(((b.x * a.y - b.z * a.w) - b.w * a.z) - b.y * a.x),
        ((b.w * a.w - b.x * a.x) - b.z * a.z) - b.y * a.y,
    )
}

/// `Transform.rotation` of the chain's last node (identity for an empty chain).
pub fn world_rotation(chain: &[Local]) -> Quat {
    let Some((node, ancestors)) = chain.split_last() else { return Quat::IDENTITY };
    ancestors.iter().rev().fold(node.rotation, |q, a| mul(a.rotation, q))
}

/// `Transform.position` of the chain's last node (zero for an empty chain).
pub fn world_position(chain: &[Local]) -> Vec3 {
    let Some((node, ancestors)) = chain.split_last() else { return Vec3::ZERO };
    ancestors.iter().rev().fold(node.position, |p, a| {
        let r = rotate_native(a.rotation, p.mul_elem(a.scale));
        v3(r.x + a.position.x, r.y + a.position.y, r.z + a.position.z)
    })
}

/// `Transform.rotation = q` on the chain's last node: the local rotation it stores — the parent's
/// world rotation, inverted, times `q` (not unwound level by level: a deep chain rounds otherwise).
pub fn local_for_world(chain: &[Local], q: Quat) -> Quat {
    let parent = world_rotation(&chain[..chain.len() - 1]);
    store(mul(parent.conjugate(), q))
}

/// `Transform.InverseTransformDirection` on the chain's last node.
pub fn inverse_transform_direction(chain: &[Local], v: Vec3) -> Vec3 {
    chain.iter().fold(v, |v, n| rotate_native(n.rotation.conjugate(), v))
}

/// `Transform.InverseTransformPoint` on the chain's last node [inferred: per level as
/// `inverse_transform_direction`; not in the oracle].
pub fn inverse_transform_point(chain: &[Local], p: Vec3) -> Vec3 {
    chain.iter().fold(p, |p, n| {
        let r = rotate_native(n.rotation.conjugate(), p - n.position);
        v3(r.x / n.scale.x, r.y / n.scale.y, r.z / n.scale.z)
    })
}

/// `Transform.TransformDirection` on the chain's last node.
pub fn transform_direction(chain: &[Local], v: Vec3) -> Vec3 {
    chain.iter().rev().fold(v, |v, n| rotate_native(n.rotation, v))
}

/// `Transform.TransformPoint` on the chain's last node [inferred: the per-level step of
/// `world_position`; not in the oracle — checked by the planner's probe pairs instead].
pub fn transform_point(chain: &[Local], p: Vec3) -> Vec3 {
    chain.iter().rev().fold(p, |p, n| {
        let r = rotate_native(n.rotation, p.mul_elem(n.scale));
        v3(r.x + n.position.x, r.y + n.position.y, r.z + n.position.z)
    })
}

/// A root (or child) with a stored rotation, at `position`, scale one.
pub fn local(position: Vec3, rotation: Quat) -> Local {
    Local { position, rotation: store(rotation), scale: Vec3::ONE }
}
