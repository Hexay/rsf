//! Rigidbody force calls, as UnityPlayer.so computes them before PhysX (build 26139947; addresses and
//! the dispatch they go through: research/vehicles/car-sim.md § Native). Pure: the body's pose, local
//! centre of mass and closest-point query come in, the addForce/addTorque vectors go out.

use crate::math::unity::rotate_native;
use crate::{Quat, Vec3, quat, v3};

/// The actor pose (`q`, `p`) and `centerOfMass` (local) a force call reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyFrame {
    pub q: Quat,
    pub p: Vec3,
    pub com: Vec3,
}

impl BodyFrame {
    /// `rigidBody.worldCenterOfMass` as the force calls compute it: `rotate(q, com) + p`, SSE lanes.
    pub fn world_com(&self) -> Vec3 {
        rotate_native(self.q, self.com) + self.p
    }
}

/// What `PxRigidBody::addForce` / `addTorque` receive (same mode for both).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialForce {
    pub force: Vec3,
    pub torque: Vec3,
}

/// port: Rigidbody.AddForceAtPosition(Vector3,Vector3,ForceMode) (0xda8150) — `None` for a zero force (no PhysX call); torque
/// `(point − worldCOM) × force` in the native lane order.
pub fn force_at_position(body: &BodyFrame, force: Vec3, point: Vec3) -> Option<SpatialForce> {
    if force.x == 0.0 && force.y == 0.0 && force.z == 0.0 {
        return None;
    }
    let r = point - body.world_com();
    let (f, r) = (force, r);
    let t0 = f.y * r.x - r.y * f.x;
    let t1 = f.z * r.y - r.z * f.y;
    let t2 = f.x * r.z - r.x * f.z;
    Some(SpatialForce { force, torque: v3(t1, t2, t0) })
}

/// port: Rigidbody.AddExplosionForce(float,Vector3,float,float,ForceMode) (0xda7b60) — `closest(point)` is the body's
/// ClosestPointOnBounds query (dispatch slot 0x28): the nearest point and its squared distance.
/// Returns the force call AddForceAtPosition makes, or `None` when the falloff leaves no force.
pub fn explosion_force(
    body: &BodyFrame,
    force: f32,
    pos: Vec3,
    radius: f32,
    upwards: f32,
    mut closest: impl FnMut(Vec3) -> (Vec3, f32),
) -> Option<SpatialForce> {
    let lifted = v3(pos.x, pos.y - upwards, pos.z);
    let (point, sqr) = if upwards == 0.0 {
        closest(pos)
    } else {
        let (_, sqr) = closest(pos);
        (closest(lifted).0, sqr)
    };
    let falloff = if radius > 1e-6 {
        let t = sqr.sqrt() / radius;
        let m = if 1.0 < t { 1.0 } else { t };
        if t < 0.0 { 1.0 } else { 1.0 - m }
    } else {
        1.0
    };
    let mut d = point - lifted;
    let len = length(d);
    if len > 1e-6 {
        d = v3(d.x / len, d.y / len, d.z / len);
    } else {
        // the native fallback keeps this direction unnormalised
        d = body.world_com() - lifted;
        if length(d) <= 1e-5 {
            d = v3(0.0, 1.0, 0.0);
        }
    }
    let k = falloff * force;
    force_at_position(body, v3(k * d.x, k * d.y, d.z * k), point)
}

/// One tools/unity-native physx_oracle `ef` line (fields after the tag) through `explosion_force`, as
/// the oracle answers it: `<calls> <force> <torque>` (f32 hex), without the query count.
#[doc(hidden)]
pub fn oracle_ef_line(fields: &[&str]) -> String {
    let w: Vec<f32> = fields.iter().map(|s| f32::from_bits(u32::from_str_radix(s, 16).unwrap_or(0))).collect();
    let v = |i: usize| v3(w[i], w[i + 1], w[i + 2]);
    let body = BodyFrame { q: quat(w[13], w[14], w[15], w[16]), p: v(17), com: v(20) };
    let (min, max) = (v(7), v(10));
    let out = explosion_force(&body, w[0], v(1), w[4], w[5], |p| oracle_box_closest(min, max, p));
    let (n, f, t) = out.map_or((0, Vec3::ZERO, Vec3::ZERO), |s| (1, s.force, s.torque));
    let bits = [f.x, f.y, f.z, t.x, t.y, t.z].map(|x| format!("{:08x}", x.to_bits())).join(" ");
    format!("{n} {bits}")
}

/// The oracle's fake closest-point answer (not vanilla's query): `point` clamped to `[min, max]`, the
/// squared distance summed x, y, z.
fn oracle_box_closest(min: Vec3, max: Vec3, point: Vec3) -> (Vec3, f32) {
    let clamp = |x: f32, lo: f32, hi: f32| if x < lo { lo } else if x > hi { hi } else { x };
    let c = v3(clamp(point.x, min.x, max.x), clamp(point.y, min.y, max.y), clamp(point.z, min.z, max.z));
    let d = c - point;
    (c, (d.x * d.x + d.y * d.y) + d.z * d.z)
}

/// `sqrt((x² + y²) + z²)`, the native lane order.
fn length(d: Vec3) -> f32 {
    ((d.x * d.x + d.y * d.y) + d.z * d.z).sqrt()
}

pub mod attach;
pub mod body;
pub mod bounds;
pub mod closest;
pub mod integrate;
pub mod mass;
pub mod mass_aabb;
pub mod record;
pub mod shape_pose;
pub mod shared;
pub mod unity_mass;

#[cfg(test)]
mod tests;
