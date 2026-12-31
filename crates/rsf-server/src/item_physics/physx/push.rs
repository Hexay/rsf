//! A push's Rigidbody calls (`vehicle::push_action`) on the body the scene holds: a boat's, a car's or a ride's.

use bevy_ecs::prelude::*;
use rsf_physics::rigid::{BodyFrame, force_at_position};
use rsf_physics::{Vec3, v3};

use super::{PhysxBody, Scene, boat, rides};
use crate::vehicle::push_action::{Call, Mode};

/// PxForceMode
const FORCE: u32 = 0;
const IMPULSE: u32 = 1;
const VELOCITY_CHANGE: u32 = 2;

pub struct Pushed {
    /// Its body in `Scene::world`.
    pub id: u32,
    /// `Rigidbody.mass`
    pub mass: f32,
}

fn arr(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

/// `vehicle`'s non-kinematic body, if the scene holds one.
pub fn body(world: &World, vehicle: Entity) -> Option<Pushed> {
    if let Some(&PhysxBody::Live { id, .. }) = world.get::<PhysxBody>(vehicle) {
        return Some(Pushed { id, mass: boat::held(world, vehicle)?.mass });
    }
    let s = world.get_non_send::<Scene>()?;
    if let Some(c) = s.cars.iter().find(|c| c.e == vehicle) {
        let mass = world.get::<crate::vehicle::engine::Engine>(vehicle)?.0.car.body.mass;
        return (!c.kinematic).then_some(Pushed { id: c.id, mass });
    }
    let id = s.rides.iter().find(|r| r.e == vehicle)?.id;
    Some(Pushed { id, mass: rides::mass(world, vehicle)? })
}

/// `rigidBody.linearVelocity` and `rigidBody.IsSleeping()` of a vehicle the scene holds or is about to.
pub fn motion(world: &World, vehicle: Entity) -> Option<(Vec3, bool)> {
    if let Some(&PhysxBody::Pending { v: [x, y, z], asleep, .. }) = world.get::<PhysxBody>(vehicle) {
        return Some((v3(x, y, z), asleep));
    }
    let id = body(world, vehicle)?.id;
    let st = world.get_non_send::<Scene>()?.world.state(id);
    Some((v3(st.v[0], st.v[1], st.v[2]), st.sleeping == 1))
}

/// `if (rigidBody.IsSleeping()) rigidBody.WakeUp()`
pub fn wake(world: &mut World, vehicle: Entity, b: &Pushed) {
    if let Some(mut s) = world.get_non_send_mut::<Scene>()
        && s.world.state(b.id).sleeping == 1
    {
        s.world.wake(b.id);
    }
    if let Some(mut body) = world.get_mut::<PhysxBody>(vehicle) {
        *body = PhysxBody::Live { id: b.id, asleep: false };
    }
}

/// port: BaseVehicle.OnPhysicsNeighbourChanged — `rigidBody.WakeUp()`, awake or not.
#[crate::probe::hit]
pub fn on_physics_neighbour_changed(world: &mut World, vehicle: Entity) {
    if !crate::deployable::ctx::is(world, vehicle, "BaseVehicle") {
        return;
    }
    let Some(b) = body(world, vehicle) else { return };
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.world.wake(b.id);
    }
    wake(world, vehicle, &b);
}

pub fn apply(world: &mut World, b: &Pushed, calls: &[Call]) {
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let mode = |m| if m == Mode::Impulse { IMPULSE } else { VELOCITY_CHANGE };
    for &call in calls {
        let st = s.world.state(b.id);
        let q = rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]);
        match call {
            Call::Force(f, m) => s.world.add_force_torque(b.id, arr(f), [0.0; 3], mode(m)),
            Call::RelativeTorque(t, m) => s.world.add_force_torque(b.id, [0.0; 3], arr(q.rotate(t)), mode(m)),
            Call::ForceAt(f, at) => {
                let com = s.world.mass_frame(b.id).com_pose;
                let frame = BodyFrame { q, p: v3(st.p[0], st.p[1], st.p[2]), com: v3(com[0], com[1], com[2]) };
                if let Some(f) = force_at_position(&frame, f, at) {
                    s.world.add_force_torque(b.id, arr(f.force), arr(f.torque), IMPULSE);
                }
            }
        }
    }
}

/// `vehicle`'s `rigidBody.angularVelocity`
pub fn spin(world: &World, vehicle: Entity) -> Option<Vec3> {
    let id = body(world, vehicle)?.id;
    let [x, y, z] = world.get_non_send::<Scene>()?.world.state(id).w;
    Some(v3(x, y, z))
}

/// `rigidBody.AddTorque(torque)`
pub fn add_torque(world: &mut World, b: &Pushed, torque: [f32; 3]) {
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.world.add_force_torque(b.id, [0.0; 3], torque, FORCE);
    }
}

/// `rigidBody.angularDamping = damping`; a ride's drag stays.
pub fn set_angular_damping(world: &mut World, vehicle: Entity, b: &Pushed, damping: f32) {
    let Some(drag) = rides::drag(world, vehicle) else { return };
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.world.set_damping(b.id, drag, damping);
    }
}

/// `startedFlip = 0`
pub fn start_flip(world: &mut World, boat: Entity) {
    let now = crate::determinism::start::time(world);
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.flips.insert(boat, now);
    }
}

/// `angularVelocity = Lerp(angularVelocity, zero, t)`; the seconds since the flip began, `None` when its body is gone.
pub fn damp_spin(world: &mut World, boat: Entity, t: f32) -> Option<f32> {
    let now = crate::determinism::start::time(world);
    let id = body(world, boat).map(|b| b.id);
    let mut s = world.get_non_send_mut::<Scene>()?;
    let started = *s.flips.get(&boat)?;
    let Some(id) = id else {
        s.flips.remove(&boat);
        return None;
    };
    let st = s.world.state(id);
    s.world.set_velocity(id, st.v, rsf_unity::arr::lerp(st.w, [0.0; 3], t));
    if now - started > 3.0 {
        s.flips.remove(&boat);
    }
    Some(now - started)
}
