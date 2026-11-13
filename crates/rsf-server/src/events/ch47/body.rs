//! The CH47's rigid body when nothing pins it: the step's `AddForce`/`AddRelativeTorque` sums
//! integrated as PhysX moves a lone body (velocity += a·dt, then damping; the centre of mass and
//! orientation advanced by the new velocities). No contacts: a live CH47 flies through geometry.
//! Not bit-exact (EVENTS.md § CH47 physics); the world check pins vanilla's poses instead.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, quat, v3};

use super::Ch47;
use crate::item_physics::FIXED_DT;
use crate::math::unity::{mul, rotate};

/// One fixed step's `ForceMode.Force` calls, in call order.
#[derive(Debug, Clone, Default)]
pub struct Forces {
    pub force: Vec<PVec3>,
    pub relative_torque: Vec<PVec3>,
}

/// The spawned body's constants (truth ch47.json `body`).
#[derive(Debug, Clone, Copy)]
pub struct Body {
    pub mass: f32,
    pub drag: f32,
    pub angular_drag: f32,
    pub center_of_mass: PVec3,
    pub inertia: PVec3,
    pub inertia_rotation: Quat,
    pub max_angular_velocity: f32,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            mass: 500.0,
            drag: 0.5,
            angular_drag: 0.8,
            center_of_mass: v3(0.0, 2.4, 0.0),
            inertia: v3(10152.4, 9943.5, 1031.7),
            inertia_rotation: Quat::IDENTITY,
            max_angular_velocity: 7.0,
        }
    }
}

pub fn mass(world: &World) -> f32 {
    world.get_resource::<super::data::Ch47Data>().map_or(Body::default().mass, |d| d.body.mass)
}

fn conj(q: Quat) -> Quat {
    quat(-q.x, -q.y, -q.z, q.w)
}

/// One fixed step of the free body under `f` and gravity.
pub fn integrate(world: &World, h: &mut Ch47, f: &Forces) {
    let b = world.get_resource::<super::data::Ch47Data>().map_or_else(Body::default, |d| d.body);
    let dt = FIXED_DT;
    let sum = f.force.iter().fold(PVec3::ZERO, |a, &x| a + x);
    h.vel = (h.vel + (sum * (1.0 / b.mass) + v3(0.0, -9.81, 0.0)) * dt) * (1.0 - b.drag * dt).max(0.0);
    let torque = f.relative_torque.iter().fold(PVec3::ZERO, |a, &t| a + rotate(h.rot, t));
    // world → principal axes, I⁻¹, back
    let frame = mul(h.rot, b.inertia_rotation);
    let local = rotate(conj(frame), torque);
    let accel = v3(local.x / b.inertia.x, local.y / b.inertia.y, local.z / b.inertia.z);
    let mut w = (h.angvel + rotate(frame, accel) * dt) * (1.0 - b.angular_drag * dt).max(0.0);
    let speed = w.length();
    if speed > b.max_angular_velocity {
        w = w * (b.max_angular_velocity / speed);
    }
    h.angvel = w;
    let com = h.pos + rotate(h.rot, b.center_of_mass) + h.vel * dt;
    let spin = mul(quat(w.x, w.y, w.z, 0.0), h.rot);
    let q = quat(h.rot.x + spin.x * 0.5 * dt, h.rot.y + spin.y * 0.5 * dt, h.rot.z + spin.z * 0.5 * dt, h.rot.w + spin.w * 0.5 * dt);
    h.rot = q.normalized();
    h.pos = com - rotate(h.rot, b.center_of_mass);
}
