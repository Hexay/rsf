//! A delivery drone's Update and FixedUpdate on the body it has: PhysX's (`item_physics::physx::delivery_drone`), else
//! rsf-physics' free body. The prefab has no collider (`rsf-physics list`, `rsf-assets-scan --prefab`): nothing stops it.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::drone_motors::{DroneBody, Motors, push, steer};
use super::drone_state::DeliveryFlight;
use crate::base::flags::RESERVED2;
use crate::conn::convars;
use crate::deployable::ctx;
use crate::entity::bounds::{position, rotation_of};
use crate::entity::flags_port::{FlagsUpdateMode, handle_flags_update_mode};
use crate::item_physics::{FIXED_DT, net_position, pose_write};
use crate::vehicle::parachute_body::FreeBody;
use crate::vehicle::parachute_flight::FlightBody;

impl DroneBody for FreeBody {
    fn linear_velocity(&self) -> Vec3 {
        FlightBody::linear_velocity(self)
    }

    fn angular_velocity(&self) -> Vec3 {
        FreeBody::angular_velocity(self)
    }

    fn accelerate(&mut self, f: Vec3) {
        self.add_force_acceleration(f);
    }

    fn spin(&mut self, t: Vec3) {
        self.add_torque_acceleration(t);
    }
}

fn motors(world: &World, e: Entity) -> Option<Motors> {
    let io = ctx::prefab(world, e)?.io.as_ref()?;
    let f = |k: &str| io.get(k)?.as_f64().map(|v| v as f32);
    let over = |name: &str, field: f32| Some(convars::float(world, name, 0.0)).filter(|&v| v > 0.0).unwrap_or(field);
    Some(Motors {
        altitude: over("drone.altitudespeedoverride", f("altitudeAcceleration")?),
        movement: over("drone.movementspeedoverride", f("movementAcceleration")?),
        yaw_speed: f("yawSpeed")?,
        upright_speed: f("uprightSpeed")?,
        upright_prediction: f("uprightPrediction")?,
        upright_dot: f("uprightDot")?,
        lean_weight: f("leanWeight")?,
        lean_max_velocity: f("leanMaxVelocity")?,
        service_ceiling: convars::float(world, "hotairballoon.serviceceiling", 175.0),
        minimum_terrain: convars::float(world, "hotairballoon.minimumaltitudeterrain", 25.0),
    })
}

/// The drones, by net id.
/// TODO(exact): Unity's order of their Update and FixedUpdate.
fn drones(world: &mut World) -> Vec<Entity> {
    let mut all: Vec<(u64, Entity)> =
        crate::entity::net_cached::with_query::<(Entity, &crate::entity::Networkable), With<DeliveryFlight>, _>(world, |q, w| q.iter(w).map(|(e, n)| (n.id.0, e)).collect());
    all.sort_unstable_by_key(|d| d.0);
    all.into_iter().map(|d| d.1).collect()
}

fn terrain(world: &World, at: Vec3) -> f32 {
    crate::world::terrain_meta_maps::height_map(world).map_or(0.0, |h| h.height(at.x, at.z))
}

#[cfg(feature = "physx")]
fn in_physx(world: &World) -> bool {
    crate::item_physics::physx::enabled(world)
}

/// `body.linearVelocity`
pub fn linear_velocity(world: &World, e: Entity) -> Vec3 {
    #[cfg(feature = "physx")]
    if in_physx(world) {
        return crate::item_physics::physx::parachute::linear_velocity(world, e).unwrap_or(Vec3::ZERO);
    }
    world.get::<DeliveryFlight>(e).and_then(|f| f.body.as_deref()).map_or(Vec3::ZERO, FlightBody::linear_velocity)
}

/// Every drone's Update, after the frame's physics and before its invokes.
pub fn frame(world: &mut World) {
    for e in drones(world) {
        update_server(world, e);
    }
}

/// port: Drone.Update_Server
#[crate::probe::hit]
pub fn update_server(world: &mut World, e: Entity) {
    let (dt, now) = (crate::determinism::start::delta(world), ctx::now(world));
    let (Some(at), Some(target)) = (position(world, e), world.get::<DeliveryFlight>(e).and_then(|f| f.target)) else { return };
    let input = steer(target, linear_velocity(world, e), (at, rotation_of(world, e)), terrain(world, at), dt);
    if let Some(mut f) = world.get_mut::<DeliveryFlight>(e) {
        (f.input, f.last_input) = (input, now);
    }
}

/// Every drone's FixedUpdate and, without a PhysX scene, its body's physics step.
pub fn fixed_step(world: &mut World) {
    for e in drones(world) {
        let rate = ctx::prefab(world, e).and_then(|p| p.position_tick).map(|t| t.0);
        // sent by `net_position::run_fixed_late`
        if let Some(rate) = rate.filter(|_| world.get::<net_position::PositionTick>(e).is_none()) {
            net_position::start_fixed_step(world, e, rate);
        }
        #[cfg(feature = "physx")]
        if in_physx(world) {
            crate::item_physics::physx::delivery_drone::fixed_update(world, e);
            continue;
        }
        free_step(world, e);
    }
}

/// port: Drone.FixedUpdate — on `body`.
#[crate::probe::hit(vector = super::drone_vector::fixed_update)]
pub fn fixed_update(world: &mut World, e: Entity, body: &mut impl DroneBody) {
    let Some(k) = motors(world, e) else { return };
    let (Some(at), q) = (position(world, e), rotation_of(world, e)) else { return };
    let ground = terrain(world, at);
    let Some(mut f) = world.get_mut::<DeliveryFlight>(e) else { return };
    let on = f.target.is_some() && (!f.grounded || f.input.throttle > 0.0);
    if on {
        f.grounded = false;
        let (input, mut avg) = (f.input, f.avg_terrain_height);
        push(body, &k, &input, (at, q), &mut avg, (ground, FIXED_DT));
        f.avg_terrain_height = avg;
    }
    if ctx::set_local(world, e, RESERVED2, on) {
        handle_flags_update_mode(world, e, FlagsUpdateMode::SendNetworkUpdateFlags);
    }
}

/// Built where the drone stands; `None` without its Rigidbody.
pub(super) fn build(world: &World, e: Entity) -> Option<Box<FreeBody>> {
    let rb = ctx::prefab(world, e)?.components.root_body()?;
    let mut body = FreeBody::bare(rb.mass?, position(world, e)?, rotation_of(world, e))?;
    body.set_damping(rb.drag?, rb.angular_drag?);
    Some(Box::new(body))
}

fn free_step(world: &mut World, e: Entity) {
    let held = world.get_mut::<DeliveryFlight>(e).and_then(|mut f| f.body.take());
    let Some(mut b) = held.or_else(|| build(world, e)) else { return };
    fixed_update(world, e, &mut *b);
    b.step(FIXED_DT);
    let (p, q) = b.pose();
    if let Some(mut f) = world.get_mut::<DeliveryFlight>(e) {
        f.body = Some(b);
    }
    pose_write::write(world, e, p, q);
}
