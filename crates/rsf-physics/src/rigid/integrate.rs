//! One PhysX simulate step of a body with no contacts or joints (PhysX 4.1.2 lowleveldynamics
//! DyBodyCoreIntegrator.h, PGS): unconstrained velocity, then integrateCore's pose update.
//! research/vehicles/car-sim.md § d3 checks it against the car-fall capture.

use super::body::Body;
use crate::math::physx::quat_mul;
use crate::{Vec3, quat, v3};

/// The per-step inputs Unity hands PhysX for one body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub gravity: Vec3,
    pub dt: f32,
    /// `Rigidbody.drag` / `angularDrag` (PxRigidBody linear/angular damping).
    pub lin_damping: f32,
    pub ang_damping: f32,
    /// `Rigidbody.maxAngularVelocity` squared (Unity's default 7).
    pub max_ang_vel_sq: f32,
}

fn scale(v: Vec3, s: f32) -> Vec3 {
    v3(v.x * s, v.y * s, v.z * s)
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    v3(a.x + b.x, a.y + b.y, a.z + b.z)
}

fn mag_sq(v: Vec3) -> f32 {
    v.x * v.x + v.y * v.y + v.z * v.z
}

impl Body {
    /// Sc::BodySim::updateForces before [`Body::integrate`]: the velocity changes, then the accelerations over `dt`, join
    /// the velocities; the accumulators empty.
    pub fn apply_accumulated(&mut self, dt: f32) {
        self.lin_vel = add(add(self.lin_vel, self.lin_dv), scale(self.lin_acc, dt));
        self.ang_vel = add(add(self.ang_vel, self.ang_dv), scale(self.ang_acc, dt));
        (self.lin_dv, self.ang_dv, self.lin_acc, self.ang_acc) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
    }

    /// bodyCoreComputeUnconstrainedVelocity then integrateCore with no solver deltas: gravity, damping (clamped at 0),
    /// the angular clamp, `body2World.p += v·dt`, the closed-form quaternion step. The linear clamp (PhysX's 1e16
    /// default, squared) never binds a car. TODO(exact): accumulated forces (`lin_acc`/`ang_acc`) and contacts.
    pub fn integrate(&mut self, s: &Step) {
        let lm = 1.0 - s.lin_damping * s.dt;
        let am = 1.0 - s.ang_damping * s.dt;
        let g = scale(s.gravity, s.dt);
        let v = scale(add(self.lin_vel, scale(g, 1.0)), if lm >= 0.0 { lm } else { 0.0 });
        let mut w = scale(self.ang_vel, if am >= 0.0 { am } else { 0.0 });
        let wsq = mag_sq(w);
        if wsq > s.max_ang_vel_sq {
            w = scale(w, (s.max_ang_vel_sq / wsq).sqrt());
        }
        self.lin_vel = v;
        self.ang_vel = w;
        let b = &mut self.body2world;
        b.p = add(b.p, scale(v, s.dt));
        let wsq = mag_sq(w);
        if wsq != 0.0 {
            let w_len = wsq.sqrt();
            let half = s.dt * w_len * 0.5;
            let (sn, c) = half.sin_cos();
            let k = sn / w_len;
            let pqr = scale(w, k);
            let q0 = b.q;
            let r = quat_mul(quat(pqr.x, pqr.y, pqr.z, 0.0), q0);
            let r = quat(r.x + q0.x * c, r.y + q0.y * c, r.z + q0.z * c, r.w + q0.w * c);
            b.q = crate::math::physx::quat_normalized(r);
        }
    }
}
