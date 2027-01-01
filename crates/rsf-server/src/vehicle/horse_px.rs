//! A RidableHorse the PhysX scene simulates (item_physics/physx/cars, `rsf.physx.rides`): its Rigidbody and its one
//! WheelCollider for `rsf_vehicle::horse_drive`.

use bevy_ecs::prelude::*;
use rsf_unity::arr;
use rsf_vehicle::horse::Body;
use rsf_vehicle::horse_drive::{Drive, Rig};
use rsf_vehicle::horse_water::Line;

use super::conditionals::data::ModuleData;
use super::conditionals::ride_bodies::RideFrame;
use crate::entity::Networkable;
use crate::item_physics::physx::cars;

/// PxForceMode
const FORCE: u32 = 0;
const ACCELERATION: u32 = 3;

fn frame(world: &World, e: Entity) -> Option<RideFrame> {
    Some(world.get_resource::<ModuleData>()?.rides.get(&world.get::<Networkable>(e)?.prefab_id)?.frame)
}

/// `rigidBody.mass`
pub fn mass(world: &World, e: Entity) -> Option<f32> {
    frame(world, e).map(|f| f.mass)
}

/// The water at `WorldSpaceBounds().ToBounds()`. TODO(exact): volumes count by overlap, not by the horse's `triggers`.
pub fn water(world: &mut World, e: Entity) -> Option<Line> {
    let b = crate::stability::queue::aabb_bounds(world, e)?;
    let info = crate::item_physics::live_water::water_info_in(world, &b);
    Some(Line { valid: info.is_valid, surface: info.surface_level, bottom: b.center.y - b.extents.y, top: b.center.y + b.extents.y })
}

/// `body` with the scene's Rigidbody in it, if the scene holds the horse.
pub fn body(world: &World, e: Entity, normals: [[f32; 3]; 5], body: Body) -> Body {
    let (Some(st), Some(f)) = (cars::state(world, e), frame(world, e)) else { return body };
    let mass = f.mass;
    let (p, q) = crate::entity::bounds::world_frame(world, e);
    let (damping, centre_y) = ((f.drag, f.angular_drag), (p + q.rotate(f.centre_of_mass)).y);
    let axis = |x, y, z| arr::arr(q.rotate(rsf_physics::v3(x, y, z)));
    let forward = axis(0.0, 0.0, 1.0);
    let rig = Rig { mass, velocity: st.v, angular_velocity: st.w, forward, up: axis(0.0, 1.0, 0.0), rotation: st.q, normals, damping, centre_y };
    Body {
        asleep: Some(st.sleeping == 1),
        angular_speed: arr::magnitude(st.w),
        forward_speed: arr::dot(st.v, forward),
        rig: Some(rig),
        ..body
    }
}

/// `rigidBody.AddForceAtPosition(force, at)`
pub fn push_at(world: &mut World, e: Entity, force: rsf_physics::Vec3, at: rsf_physics::Vec3) {
    let Some(id) = cars::with_car(world, e, |_, c| c.id) else { return };
    let Some(frame) = crate::item_physics::physx::boat_forces::frame(world, id) else { return };
    let Some(f) = rsf_physics::rigid::force_at_position(&frame, force, at) else { return };
    cars::with_car(world, e, |px, c| px.add_force_torque(c.id, arr::arr(f.force), arr::arr(f.torque), FORCE));
}

pub fn awake(world: &mut World, e: Entity, awake: bool) {
    cars::with_car(world, e, |px, c| {
        if c.enabled[0] != awake {
            c.set_wheel_enabled(0, awake);
        }
        match (px.state(c.id).sleeping == 1, awake) {
            (true, true) => px.wake(c.id),
            (false, false) => px.sleep(c.id),
            _ => {}
        }
    });
}

/// TODO(exact): `MoveRotation` of a non-kinematic body is taken as an assigned rotation (as parachute_flight.rs does).
/// TODO(exact): a turning horse's roll and pitch rates end up to 0.29 deg/s off (one-step, wheels-drive-v1 24970):
/// vanilla's spin ends turned by what `MoveRotation` turned the body, the place as if it hadn't. Turning it before the
/// wheels' step puts the sideways speed off, before `simulate` the place.
pub fn drive(world: &mut World, e: Entity, d: &Drive) {
    cars::with_car(world, e, |px, c| {
        if let Some((linear, angular)) = d.damping {
            px.set_damping(c.id, linear, angular);
        }
        if let Some(q) = d.rotation {
            let p = px.state(c.id).p;
            px.set_body_pose(c.id, [p[0], p[1], p[2], q[0], q[1], q[2], q[3]], true);
        }
        let st = px.state(c.id);
        if d.velocity.is_some() || d.angular_velocity.is_some() {
            px.set_velocity(c.id, d.velocity.unwrap_or(st.v), d.angular_velocity.unwrap_or(st.w));
        }
        for &f in &d.forces {
            px.add_force_torque(c.id, f, [0.0; 3], FORCE);
        }
        for &a in &d.accelerations {
            px.add_force_torque(c.id, a, [0.0; 3], ACCELERATION);
        }
        if let Some(y) = d.turn {
            let q = rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]);
            px.add_force_torque(c.id, [0.0; 3], arr::arr(q.rotate(rsf_physics::v3(0.0, y, 0.0))), ACCELERATION);
        }
        let (motor, brake, steer) = c.controls[0];
        c.controls[0] = (d.motor.unwrap_or(motor), d.brake.unwrap_or(brake), steer);
        if let Some((forward, sideways)) = d.stiffness {
            let mut t = super::heli_px::tyre(&c.rigs[0]);
            (t.forward.stiffness, t.sideways.stiffness) = (forward, sideways);
            c.veh.set_tire(0, &t);
        }
    });
}
