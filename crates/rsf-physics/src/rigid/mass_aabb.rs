//! computeMassAndDiagInertia's ill-conditioned branch (0x1e70fb0, build 26139947; ExtRigidBodyExt.cpp:80–99): a
//! diagonal not all positive is replaced by a box's, the body's world AABB brought into the actor frame
//! (`PxBounds3::transformFast(getGlobalPose().getInverse(), getWorldBounds())`), at the computed mass, in an
//! identity frame; the centre of mass is kept. Checked against the native code by `rsf-physics mass-check`.

use super::mass::{Inertia, from_quat};
use crate::math::physx::{rotate, rotate_inv};
use crate::{Quat, Vec3, quat, v3};

/// What the branch reads from the actor: getWorldBounds (vfunc +0x50, inflation 1.01, `bounds::actor_world_bounds`)
/// as (min, max), and getGlobalPose (vfunc +0x98) as (q, p).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Actor {
    pub bounds: (Vec3, Vec3),
    pub q: Quat,
    pub p: Vec3,
}

fn abs(v: Vec3) -> Vec3 {
    v3(v.x.abs(), v.y.abs(), v.z.abs())
}

/// The replacement diagonal for an inertia computer of mass `mass` (`inertiaComp.getMass()`).
pub fn box_tensor(mass: f32, a: &Actor) -> Vec3 {
    let inv_q = quat(-a.q.x, -a.q.y, -a.q.z, a.q.w);
    let inv_p = rotate_inv(a.q, -a.p);
    let (lo, hi) = a.bounds;
    let center = (lo + hi) * 0.5;
    let ext = (hi - lo) * 0.5;
    let c = rotate(inv_q, center) + inv_p;
    let m = from_quat(inv_q);
    let w = abs(m[0] * ext.x) + abs(m[1] * ext.y) + abs(m[2] * ext.z);
    let (lo, hi) = (c - w, c + w);
    let mut it = Inertia::cuboid((hi - lo) * 0.5);
    let s = mass / it.mass;
    it.scale_density(s);
    v3(it.i[0].x, it.i[1].y, it.i[2].z)
}
