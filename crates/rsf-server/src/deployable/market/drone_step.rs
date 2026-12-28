//! A delivery drone's Update and FixedUpdate on the body it has: PhysX's (`item_physics::physx::delivery_drone`), else
//! rsf-physics' free body, as a parachute's (`vehicle::parachute_step`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::drone::DeliveryFlight;
use super::drone_motors::{DroneBody, Motors, push, steer};
use crate::base::flags::RESERVED2;
use crate::conn::convars;
use crate::deployable::ctx;
use crate::entity::bounds::{position, rotation_of};
use crate::entity::flags_port::{FlagsUpdateMode, handle_flags_update_mode};
use crate::item_physics::{FIXED_DT, net_position, pose_write};
use crate::physics::Physics;
use crate::truth::layers;
use crate::vehicle::parachute_body::{FreeBody, touches};
use crate::vehicle::parachute_flight::FlightBody;

/// The Rigidbody of a drone flying without a PhysX scene.
#[derive(Debug, Clone)]
pub struct FreeFlight {
    body: FreeBody,
    collides: layers::Matrix,
}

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

fn number(world: &World, e: Entity, field: &str) -> f32 {
    let value = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(field)?.as_f64());
    value.map_or(0.0, |v| v as f32)
}

/// The drones, by net id.
/// TODO(exact): Unity's order of their Update and FixedUpdate.
fn drones(world: &mut World) -> Vec<Entity> {
    let mut q = world.query_filtered::<(Entity, &crate::entity::Networkable), With<DeliveryFlight>>();
    let mut all: Vec<(u64, Entity)> = q.iter(world).map(|(e, n)| (n.id.0, e)).collect();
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
    world.get::<DeliveryFlight>(e).and_then(|f| f.body.as_ref()).map_or(Vec3::ZERO, |b| FlightBody::linear_velocity(&b.body))
}

/// Every drone's Update, after the frame's physics and before its invokes.
pub fn frame(world: &mut World) {
    let dt = crate::determinism::start::delta(world);
    for e in drones(world) {
        let (Some(at), Some(target)) = (position(world, e), world.get::<DeliveryFlight>(e).and_then(|f| f.target)) else { continue };
        let input = steer(target, linear_velocity(world, e), (at, rotation_of(world, e)), terrain(world, at), dt);
        if let Some(mut f) = world.get_mut::<DeliveryFlight>(e) {
            f.input = input;
        }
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

/// `Drone.FixedUpdate` on `body`.
/// TODO(exact): a body asleep without a target turns kinematic on the ground; a delivery drone has its target 0.25 s
/// after it spawns at the latest, before PhysX puts it to sleep.
pub fn fixed_update(world: &mut World, e: Entity, body: &mut impl DroneBody) {
    let Some(k) = motors(world, e) else { return };
    let (Some(at), q, now) = (position(world, e), rotation_of(world, e), f64::from(crate::sim::realtime(world))) else { return };
    let (ground, pause) = (terrain(world, at), number(world, e, "collisionDisableTime"));
    let Some(mut f) = world.get_mut::<DeliveryFlight>(e) else { return };
    let off = f.target.is_none() || (f.grounded && f.input.throttle <= 0.0);
    let stopped = f.last_collision > 0.0 && now - f.last_collision < f64::from(pause);
    if !off {
        f.grounded = false;
        let (input, mut avg) = (f.input, f.avg_terrain_height);
        push(body, &k, &input, (at, q), &mut avg, (ground, FIXED_DT), stopped);
        f.avg_terrain_height = avg;
    }
    let on = !off && !stopped;
    if ctx::set_local(world, e, RESERVED2, on) {
        handle_flags_update_mode(world, e, FlagsUpdateMode::SendNetworkUpdateFlags);
    }
}

/// port: Drone.OnCollisionEnter — a touch at `speed` (relative).
#[crate::probe::hit]
pub fn on_collision_enter(world: &mut World, e: Entity, speed: f32) {
    let now = f64::from(crate::sim::realtime(world));
    if let Some(mut f) = world.get_mut::<DeliveryFlight>(e) {
        f.last_collision = now;
    }
    if speed > number(world, e, "hurtVelocityThreshold") {
        let amount = rsf_unity::mathf::pow(speed, number(world, e, "hurtDamagePower"));
        crate::combat::hurt_call::hurt_amount(world, e, amount, crate::combat::damage::FALL, None, false);
    }
}

/// Built where the drone stands; `None` without its colliders, mass or the layer matrix.
fn build(world: &World, e: Entity) -> Option<Box<FreeFlight>> {
    let info = ctx::prefab(world, e)?;
    let rb = info.components.root_body()?;
    let mut body = FreeBody::new(&world.get_resource::<Physics>()?.library, info.id, rb.mass?, position(world, e)?, rotation_of(world, e))?;
    body.set_damping(rb.drag?, rb.angular_drag?);
    let collides = layers::load(&world.get_resource::<crate::config::ServerConfig>()?.truth).unwrap_or_else(|e| {
        tracing::warn!("delivery drone: {e}");
        [0; 32]
    });
    Some(Box::new(FreeFlight { body, collides }))
}

/// TODO(exact): no contact solver, so a drone that touches something stops where it was (`vehicle::parachute_body`).
fn free_step(world: &mut World, e: Entity) {
    let held = world.get_mut::<DeliveryFlight>(e).and_then(|mut f| f.body.take());
    let Some(mut b) = held.or_else(|| build(world, e)) else { return };
    fixed_update(world, e, &mut b.body);
    let mut next = b.body.clone();
    next.step(FIXED_DT);
    let pose = next.pose();
    let touched = touches_at(world, e, &b.collides, pose);
    let speed = rsf_unity::unity::magnitude(FlightBody::linear_velocity(&next));
    if touched {
        b.body.rest();
    } else {
        b.body = next;
    }
    if let Some(mut f) = world.get_mut::<DeliveryFlight>(e) {
        f.body = Some(b);
    }
    if touched {
        on_collision_enter(world, e, speed);
    } else {
        pose_write::write(world, e, pose.0, pose.1);
    }
}

fn touches_at(world: &World, e: Entity, collides: &layers::Matrix, pose: (Vec3, rsf_physics::Quat)) -> bool {
    let (Some(prefab), Some(physics)) = (ctx::prefab(world, e).map(|p| p.id), world.get_resource::<Physics>()) else { return false };
    touches(&physics.world, &physics.library, collides, prefab, pose, &[ctx::net_id(world, e)])
}
