//! A PxRigidDynamic's mass and force state as UnityPlayer.so's PhysX holds it (build 26139947), and the Rigidbody
//! reads and eFORCE calls over it. Object layout, vtable 0x221bcc8 and the functions transcribed here:
//! research/vehicles/car-sim.md § Push 3. Every op is scalar f32 in the native order.

use super::closest::Pose;
pub use super::record::shape_list;
use super::shared::Shared;
use crate::math::physx::{quat_mul, rotate, rotate_inv};
use crate::{Quat, Vec3, quat, v3};

/// The state the Rigidbody accessors and force calls read: PhysX keeps inverses and the centre-of-mass frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    /// The actor's shapes in getShapes order as tools/tap PxShapes.Record words (`shape_list` parses them).
    pub shapes: Shared<Vec<u32>>,
    /// Unity's cached `Rigidbody.mass` (native Rigidbody +0xa0; get 0xda8df0), not derived from `inv_mass`.
    pub mass: f32,
    /// Sc::BodyCore inverse mass (core+0x8c) and mass-space inverse inertia (core+0x80).
    pub inv_mass: f32,
    pub inv_inertia: Vec3,
    /// body2Actor as getCMassLocalPose returns it: q = `inertiaTensorRotation`, p = `centerOfMass`.
    pub cmass: Pose,
    /// Sc::BodyCore body2World (core+0xc0): the centre-of-mass frame. The actor pose derives from it.
    pub body2world: Pose,
    /// SimStateData accumulators (core+0xb0: +0, +0x10, +0x20, +0x30), zero between simulates.
    pub lin_acc: Vec3,
    pub ang_acc: Vec3,
    pub lin_dv: Vec3,
    pub ang_dv: Vec3,
    /// Sc::BodyCore linear and angular velocity (world, the centre of mass's): `integrate`.
    pub lin_vel: Vec3,
    pub ang_vel: Vec3,
    /// Each shape's collider as tools/tap PxShapes.Owners words, parallel to `shapes` (`shape_pose::owner`).
    pub owners: Shared<Vec<u32>>,
    /// Shapes a deactivated conditional took off the actor, `(shape words, owner words)` (`attach_conditional_shapes`).
    pub detached: Shared<(Vec<u32>, Vec<u32>)>,
    /// Unity's stored `centerOfMass` (native Rigidbody +0x88) once assigned; `None` while automatic (+0xba).
    pub unity_com: Option<Vec3>,
    /// `Rigidbody.isKinematic`: no mass update runs while set, whatever joins or leaves (a modular car's chassis
    /// until its ServerInit: gdb on 0x15c2aa0, research/vehicles/car-sim.md § d2 (f)); `unity_set_kinematic`.
    pub kinematic: bool,
    /// `!automaticInertiaTensor` (native Rigidbody +0xbb), once `unity_set_inertia_tensor` ran.
    pub explicit_tensor: bool,
}

const IDENTITY: Pose = Pose { q: Quat::IDENTITY, p: Vec3::ZERO };

impl Default for Body {
    fn default() -> Self {
        let z = Vec3::ZERO;
        Body { shapes: Shared::default(), mass: 0.0, inv_mass: 0.0, inv_inertia: z, cmass: IDENTITY, body2world: IDENTITY, lin_acc: z, ang_acc: z, lin_dv: z, ang_dv: z, lin_vel: z, ang_vel: z, owners: Shared::default(), detached: Shared::default(), unity_com: None, kinematic: false, explicit_tensor: false }
    }
}

/// A symmetric 3×3 as columns.
type Mat = [Vec3; 3];

impl Body {
    /// Native NpRigidDynamic::getGlobalPose (vfunc +0x98, 0x1ebd000 → 0x1ebdf30) — `body2World · body2Actor⁻¹`:
    /// `Rigidbody.position` / `.rotation` (dispatch slot 8).
    pub fn global_pose(&self) -> Pose {
        let a = self.cmass;
        let inv_q = quat(-a.q.x, -a.q.y, -a.q.z, a.q.w);
        let inv_p = rotate_inv(a.q, v3(-a.p.x, -a.p.y, -a.p.z));
        let b = self.body2world;
        Pose { q: quat_mul(b.q, inv_q), p: rotate(b.q, inv_p) + b.p }
    }

    /// Native NpRigidDynamic::setGlobalPose (vfunc +0xa0, 0x1eb8920) — `body2World = pose.getNormalized() · body2Actor`,
    /// normalized by `q · (1/√(((x²+y²)+z²)+w²))`. Unity's transform sync calls it, so a pose read back drifts by ulps.
    pub fn set_global_pose(&mut self, pose: Pose) {
        let n = normalized(pose.q);
        self.body2world = Pose { q: quat_mul(n, self.cmass.q), p: rotate(n, self.cmass.p) + pose.p };
    }

    /// Native NpRigidDynamic::setCMassLocalPose (vfunc +0xd8, 0x1eb9460; body2World via 0x1eb9920) — the actor pose
    /// is kept: `body2World = getGlobalPose() · body2Actor'`, q normalized as setGlobalPose does. Unity's
    /// automatic-inertia sync calls it twice per re-derivation (research/vehicles/car-sim.md § Push 4).
    pub fn set_cmass_local_pose(&mut self, pose: Pose) {
        let g = self.global_pose();
        let n = normalized(pose.q);
        self.cmass = Pose { q: n, p: pose.p };
        self.body2world = Pose { q: quat_mul(g.q, n), p: rotate(g.q, pose.p) + g.p };
    }

    /// Native NpRigidBodyTemplate::getMass (vfunc +0xf0, 0x1ebd2d0).
    pub fn physx_mass(&self) -> f32 {
        if self.inv_mass > 0.0 { 1.0 / self.inv_mass } else { 0.0 }
    }

    /// Native NpRigidBodyTemplate::getMassSpaceInertiaTensor (vfunc +0x108, 0x1ebd480): `Rigidbody.inertiaTensor`
    /// (dispatch slot 0x1d).
    pub fn inertia(&self) -> Vec3 {
        let inv = |x: f32| if x == 0.0 { 0.0 } else { 1.0 / x };
        v3(inv(self.inv_inertia.x), inv(self.inv_inertia.y), inv(self.inv_inertia.z))
    }

    /// Native NpRigidDynamic::addForce(eFORCE) (vfunc +0x178 → addSpatialForce 0x1eba500 → Sc::BodyCore
    /// 0x1fa52b0) — the state change: `linAcc += F · invMass` per lane. Waking is not modelled.
    pub fn add_force(&mut self, f: Vec3) {
        let m = self.inv_mass;
        self.lin_acc = v3(self.lin_acc.x + f.x * m, self.lin_acc.y + f.y * m, self.lin_acc.z + f.z * m);
    }

    /// Native NpRigidBodyTemplate::setMass (vfunc +0xe8, 0x1ebd230): `invMass = m > 0 ? 1/m : 0`.
    pub fn set_mass(&mut self, m: f32) {
        self.inv_mass = if m > 0.0 { 1.0 / m } else { 0.0 };
    }

    /// Native setMassSpaceInertiaTensor (vfunc +0x100, 0x1ebd340): per lane `x == 0 ? 0 : 1/x`.
    pub fn set_mass_space_inertia_tensor(&mut self, d: Vec3) {
        let inv = |x: f32| if x == 0.0 { 0.0 } else { 1.0 / x };
        self.inv_inertia = v3(inv(d.x), inv(d.y), inv(d.z));
    }

    /// Unity's automatic mass distribution (0x15c2aa0) for an explicit centre of mass (`cmass.p`: a modular car's
    /// `centerOfMass` is assigned, BaseModularVehicle.cs:374) and an automatic tensor: `setMassAndUpdateInertia
    /// (getMass(), &com, false)` over the shapes (mass.rs), else (no non-trigger shape) tensor (1,1,1) in an
    /// identity frame.
    pub fn update_mass_distribution(&mut self) -> Result<(), String> {
        self.update_mass_distribution_com(Some(self.cmass.p))
    }

    /// 0x15c2aa0 with Unity's explicit centre of mass, `None` while it is automatic (PhysX's from the shapes; with no
    /// computing shape the origin).
    pub fn update_mass_distribution_com(&mut self, com: Option<Vec3>) -> Result<(), String> {
        if self.kinematic {
            return Ok(());
        }
        let shapes = shape_list(&self.shapes).map_err(|t| format!("setMassAndUpdateInertia: geometry type {t} not ported"))?;
        if !super::mass::computes(&shapes) {
            self.set_mass_space_inertia_tensor(Vec3::ONE);
            self.set_cmass_local_pose(Pose { q: Quat::IDENTITY, p: com.unwrap_or(Vec3::ZERO) });
            return Ok(());
        }
        let g = self.global_pose();
        let actor = || {
            let local = shapes.iter().map(|s| (&s.geom, s.local.q, s.local.p));
            let bounds = super::bounds::actor_world_bounds(g.q, g.p, local, 1.01).ok_or("getWorldBounds: a shape has no bounds")?;
            Ok(super::mass_aabb::Actor { bounds, q: g.q, p: g.p })
        };
        let (m, diag, q, p) = super::mass::set_mass_and_update_inertia(&shapes, self.physx_mass(), com, actor)?;
        self.set_mass(m);
        self.set_mass_space_inertia_tensor(diag);
        self.set_cmass_local_pose(Pose { q, p });
        Ok(())
    }

    /// `Rigidbody.AddExplosionForce` (`rigid::explosion_force`) with ForceMode.Force over this body:
    /// slot 0x28 on `shapes` at the actor pose, then addForce + addTorque. Err when the query has no exact answer
    /// (an unported geometry type, or no shape bounds).
    pub fn add_explosion_force(&mut self, force: f32, pos: Vec3, radius: f32, upwards: f32) -> Result<(), String> {
        let shapes = shape_list(&self.shapes).map_err(|t| format!("ClosestPointOnBounds: geometry type {t} not ported"))?;
        let (g, com) = (self.global_pose(), self.cmass.p);
        let frame = super::BodyFrame { q: g.q, p: g.p, com };
        let mut answered = true;
        let push = super::explosion_force(&frame, force, pos, radius, upwards, |p| {
            super::closest::closest_point_on_bounds(g, com, &shapes, p).unwrap_or_else(|| {
                answered = false;
                (p, 0.0)
            })
        });
        if !answered {
            return Err("ClosestPointOnBounds: no shape answered".into());
        }
        if let Some(s) = push {
            self.add_force(s.force);
            self.add_torque(s.torque);
        }
        Ok(())
    }

    /// Native NpRigidDynamic::addTorque(eFORCE) (vfunc +0x180 → 0x1eba500) — `angAcc += invI_world · T`.
    pub fn add_torque(&mut self, t: Vec3) {
        let a = mul(&self.global_inv_inertia(), t);
        self.ang_acc = v3(self.ang_acc.x + a.x, self.ang_acc.y + a.y, self.ang_acc.z + a.z);
    }

    /// port: Rigidbody.GetAccumulatedForce(float) (dispatch slot 0x24, 0x15b1680): `(dv · (1/step)) · m + acc · m`.
    pub fn accumulated_force(&self, step: f32) -> Vec3 {
        let (m, inv) = (self.physx_mass(), 1.0 / step);
        let lane = |dv: f32, acc: f32| dv * inv * m + acc * m;
        v3(lane(self.lin_dv.x, self.lin_acc.x), lane(self.lin_dv.y, self.lin_acc.y), lane(self.lin_dv.z, self.lin_acc.z))
    }

    /// port: Rigidbody.GetAccumulatedTorque(float) (dispatch slot 0x25, 0x15b1720): `(1/step) · (I_w · dω) + I_w · α`,
    /// I_w from vfunc +0x210.
    pub fn accumulated_torque(&self, step: f32) -> Vec3 {
        let w = self.world_inertia();
        let (acc, dv, inv) = (mul(&w, self.ang_acc), mul(&w, self.ang_dv), 1.0 / step);
        v3(inv * dv.x + acc.x, inv * dv.y + acc.y, inv * dv.z + acc.z)
    }

    /// `Cm::transformInertiaTensor(invI, PxMat33Padded(body2World.q))` as addSpatialForce (0x1eba698) and vfunc +0x210
    /// inline it: `a·· = invI.x · M(·,0)` etc., each entry `(a·M + b·M) + c·M`.
    fn global_inv_inertia(&self) -> Mat {
        let m = padded(self.body2world.q);
        let d = self.inv_inertia;
        let (axx, axy, axz) = (d.x * m[0].x, d.x * m[0].y, d.x * m[0].z);
        let (byx, byy, byz) = (d.y * m[1].x, d.y * m[1].y, d.y * m[1].z);
        let (czx, czy, czz) = (d.z * m[2].x, d.z * m[2].y, d.z * m[2].z);
        let i00 = axx * m[0].x + byx * m[1].x + czx * m[2].x;
        let i11 = axy * m[0].y + byy * m[1].y + czy * m[2].y;
        let i22 = axz * m[0].z + byz * m[1].z + czz * m[2].z;
        let i01 = axx * m[0].y + byx * m[1].y + czx * m[2].y;
        let i02 = axx * m[0].z + byx * m[1].z + czx * m[2].z;
        let i12 = axy * m[0].z + byy * m[1].z + czy * m[2].z;
        [v3(i00, i01, i02), v3(i01, i11, i12), v3(i02, i12, i22)]
    }

    /// Native vfunc +0x210 (0x1ebc0d0) — the world inertia: the symmetric inverse of `global_inv_inertia`, identity for a
    /// zero determinant.
    fn world_inertia(&self) -> Mat {
        let g = self.global_inv_inertia();
        let (a, b, c, d, e, f) = (g[0].x, g[0].y, g[0].z, g[1].y, g[1].z, g[2].z);
        let det = a * (d * f - e * e) + b * (e * c - f * b) + c * (e * b - c * d);
        if det == 0.0 {
            return [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
        }
        let inv = 1.0 / det;
        let o00 = (d * f - e * e) * inv;
        let o01 = -((f * b - e * c) * inv);
        let o02 = (e * b - c * d) * inv;
        let o11 = (a * f - c * c) * inv;
        let o12 = -((e * a - b * c) * inv);
        let o22 = (a * d - b * b) * inv;
        [v3(o00, o01, o02), v3(o01, o11, o12), v3(o02, o12, o22)]
    }
}

/// One tools/unity-native physx_oracle `ac` line (fields after the tag) through `Body`, as the oracle answers it.
#[doc(hidden)]
pub fn oracle_ac_line(fields: &[&str]) -> String {
    let w: Vec<f32> = fields.iter().map(|s| f32::from_bits(u32::from_str_radix(s, 16).unwrap_or(0))).collect();
    let v = |i: usize| v3(w[i], w[i + 1], w[i + 2]);
    let pose = |i: usize| Pose { q: quat(w[i], w[i + 1], w[i + 2], w[i + 3]), p: v(i + 4) };
    let mut b = Body { inv_mass: w[0], inv_inertia: v(1), cmass: pose(4), body2world: pose(11), lin_acc: v(18), ang_acc: v(21), lin_dv: v(24), ang_dv: v(27), ..Body::default() };
    b.add_force(v(30));
    b.add_torque(v(33));
    let g = b.global_pose();
    let (i, f, t) = (b.inertia(), b.accumulated_force(w[36]), b.accumulated_torque(w[36]));
    let out = [g.q.x, g.q.y, g.q.z, g.q.w, g.p.x, g.p.y, g.p.z, b.physx_mass(), i.x, i.y, i.z, b.lin_acc.x, b.lin_acc.y, b.lin_acc.z];
    let out = out.into_iter().chain([b.ang_acc.x, b.ang_acc.y, b.ang_acc.z, f.x, f.y, f.z, t.x, t.y, t.z]);
    out.map(|x| format!("{:08x}", x.to_bits())).collect::<Vec<_>>().join(" ")
}

/// One physx_oracle `sg` line (cmass, pose) through `Body::set_global_pose`: body2World, then the pose read back.
#[doc(hidden)]
pub fn oracle_sg_line(fields: &[&str]) -> String {
    let w: Vec<f32> = fields.iter().map(|s| f32::from_bits(u32::from_str_radix(s, 16).unwrap_or(0))).collect();
    let pose = |i: usize| Pose { q: quat(w[i], w[i + 1], w[i + 2], w[i + 3]), p: v3(w[i + 4], w[i + 5], w[i + 6]) };
    let mut b = Body { cmass: pose(0), ..Body::default() };
    b.set_global_pose(pose(7));
    pose_answer(&b)
}

/// One physx_oracle `sc` line (cmass, body2World, new cmass) through `Body::set_cmass_local_pose`, as `sg` answers.
#[doc(hidden)]
pub fn oracle_sc_line(fields: &[&str]) -> String {
    let w: Vec<f32> = fields.iter().map(|s| f32::from_bits(u32::from_str_radix(s, 16).unwrap_or(0))).collect();
    let pose = |i: usize| Pose { q: quat(w[i], w[i + 1], w[i + 2], w[i + 3]), p: v3(w[i + 4], w[i + 5], w[i + 6]) };
    let mut b = Body { cmass: pose(0), body2world: pose(7), ..Body::default() };
    b.set_cmass_local_pose(pose(14));
    pose_answer(&b)
}

fn pose_answer(b: &Body) -> String {
    let (s, g) = (b.body2world, b.global_pose());
    let out = [s.q.x, s.q.y, s.q.z, s.q.w, s.p.x, s.p.y, s.p.z, g.q.x, g.q.y, g.q.z, g.q.w, g.p.x, g.p.y, g.p.z];
    out.map(|x| format!("{:08x}", x.to_bits())).join(" ")
}

/// `q · (1/√(((x²+y²)+z²)+w²))`, the reciprocal taken once (setGlobalPose, setCMassLocalPose, Jacobi steps,
/// NpShape::setLocalPose 0x1ed4b30).
pub(super) fn normalized(q: Quat) -> Quat {
    let s = 1.0 / (((q.x * q.x + q.y * q.y) + q.z * q.z) + q.w * q.w).sqrt();
    quat(q.x * s, q.y * s, q.z * s, q.w * s)
}

/// `PxMat33Padded(q)` as these functions inline it (`QuatGetMat33V`): `2w·v + (0, 0, 0, −1)`, its negation as
/// `0 − x` (so +0, never −0), columns `v·2q.n + (±…)`.
fn padded(q: Quat) -> Mat {
    let (x2, y2, z2, w2) = (q.x + q.x, q.y + q.y, q.z + q.z, q.w + q.w);
    let (xw, yw, zw, ww) = (q.w * x2 + 0.0, q.w * y2 + 0.0, q.w * z2 + 0.0, q.w * w2 + -1.0);
    let (nxw, nyw, nzw) = (0.0 - xw, 0.0 - yw, 0.0 - zw);
    [
        v3(x2 * q.x + ww, x2 * q.y + zw, x2 * q.z + nyw),
        v3(y2 * q.x + nzw, y2 * q.y + ww, y2 * q.z + xw),
        v3(z2 * q.x + yw, z2 * q.y + nxw, z2 * q.z + ww),
    ]
}

/// `M · v` over columns: `(c0·v.x + c1·v.y) + c2·v.z` per lane.
fn mul(m: &Mat, v: Vec3) -> Vec3 {
    let lane = |a: f32, b: f32, c: f32| a * v.x + b * v.y + c * v.z;
    v3(lane(m[0].x, m[1].x, m[2].x), lane(m[0].y, m[1].y, m[2].y), lane(m[0].z, m[1].z, m[2].z))
}
