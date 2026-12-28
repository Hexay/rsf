//! A parachute's fixed step: its position tick, `Parachute.VehicleFixedUpdate` (`parachute_flight`) on the body it has,
//! and without a PhysX scene that body's physics step. A chute with a recorded track follows the track instead, unless
//! PhysX holds it.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::parachute::{Collision, Parachute, mount_time, on_collision};
use super::parachute_body::{FreeBody, touches};
use super::parachute_flight::{FlightBody, Inputs, Tuning, vehicle_fixed_update};
use crate::config::ServerConfig;
use crate::deployable::ctx;
use crate::entity::bounds;
use crate::item_physics::{net_position, pose_write};
use crate::physics::Physics;
use crate::truth::layers;

/// The Rigidbody of a chute flying without a PhysX scene.
#[derive(Debug, Clone)]
pub struct Flight {
    body: FreeBody,
    collides: layers::Matrix,
}

/// Built where the chute stands; `None` without its colliders, mass or the layer matrix.
fn build(world: &World, e: Entity) -> Option<Flight> {
    let info = ctx::prefab(world, e)?;
    let mass = info.components.root_body()?.mass?;
    let (p, _) = bounds::world_frame(world, e);
    let body = FreeBody::new(&world.get_resource::<Physics>()?.library, info.id, mass, p, bounds::rotation_of(world, e))?;
    let collides = layers::load(&world.get_resource::<ServerConfig>()?.truth).inspect_err(|e| tracing::warn!("parachute: {e}")).ok()?;
    Some(Flight { body, collides })
}

fn pinned(world: &World, e: Entity) -> bool {
    world.get::<super::track::Track>(e).is_some()
}

#[cfg(feature = "physx")]
fn in_physx(world: &World) -> bool {
    crate::item_physics::physx::enabled(world)
}

/// The chute's body, made if it has none.
fn flight(world: &mut World, e: Entity) -> Option<Box<Flight>> {
    let held = world.get_mut::<Parachute>(e)?.flight.take();
    held.or_else(|| build(world, e).map(Box::new))
}

fn keep(world: &mut World, e: Entity, f: Box<Flight>) {
    if let Some(mut p) = world.get_mut::<Parachute>(e) {
        p.flight = Some(f);
    }
}

/// `rigidBody.linearVelocity = v`
pub fn set_linear_velocity(world: &mut World, e: Entity, v: Vec3) {
    #[cfg(feature = "physx")]
    if in_physx(world) {
        return crate::item_physics::physx::parachute::launch(world, e, v);
    }
    if pinned(world, e) {
        return;
    }
    if let Some(mut f) = flight(world, e) {
        f.body.set_linear_velocity(v);
        keep(world, e, f);
    }
}

/// `rigidBody.linearVelocity`
pub fn linear_velocity(world: &World, e: Entity) -> Vec3 {
    #[cfg(feature = "physx")]
    if in_physx(world) {
        return crate::item_physics::physx::parachute::linear_velocity(world, e).unwrap_or(Vec3::ZERO);
    }
    world.get::<Parachute>(e).and_then(|p| p.flight.as_ref()).map_or(Vec3::ZERO, |f| f.body.linear_velocity())
}

/// One fixed step of `e`; nothing for any other entity.
pub fn fixed_step(world: &mut World, e: Entity) {
    let Some(p) = world.get::<Parachute>(e) else { return };
    let (lerped_input, landed) = (p.lerped_input, p.collision.is_some());
    #[cfg(feature = "physx")]
    let physx = in_physx(world);
    #[cfg(not(feature = "physx"))]
    let physx = false;
    if pinned(world, e) && !physx {
        return;
    }
    let Some(info) = ctx::prefab(world, e) else { return };
    let (Some(tuning), rate) = (info.io.as_ref().and_then(|f| Tuning::of(f)), info.position_tick.map(|t| t.0)) else { return };
    if let Some(rate) = rate {
        if world.get::<net_position::PositionTick>(e).is_none() {
            net_position::start_fixed_step(world, e, rate);
        }
        // the tick's first run is one rate after ServerInit, in whose frame the rider got on
        if mount_time(world, e) >= rate {
            net_position::fixed_step(world, e);
        }
    }
    let i = Inputs {
        mount_time: mount_time(world, e),
        health_fraction: crate::combat::health_port::health_fraction(world, e),
        lerped_input,
        transform: bounds::rotation_of(world, e),
        fixed_delta: crate::item_physics::FIXED_DT,
    };
    #[cfg(feature = "physx")]
    if physx {
        return crate::item_physics::physx::parachute::fixed_update(world, e, &tuning, i);
    }
    if !landed {
        free_step(world, e, &tuning, &i);
    }
}

fn free_step(world: &mut World, e: Entity, k: &Tuning, i: &Inputs) {
    let Some(mut f) = flight(world, e) else { return };
    let before = f.body.clone();
    vehicle_fixed_update(&mut f.body, k, i);
    f.body.step(i.fixed_delta);
    let (p, q) = f.body.pose();
    if touched(world, e, &f, (p, q)) {
        f.body = before;
        keep(world, e, f);
        on_collision(world, e, None, &Collision::default());
        return;
    }
    keep(world, e, f);
    pose_write::write(world, e, p, q);
}

fn touched(world: &mut World, e: Entity, f: &Flight, at: (Vec3, rsf_physics::Quat)) -> bool {
    let mut own = vec![e];
    for seat in super::seats_of(world, e) {
        own.push(seat);
        own.extend(super::mount::mounted_on(world, seat));
    }
    let ignore: Vec<u64> = own.into_iter().map(|e| ctx::net_id(world, e)).collect();
    let Some(prefab) = ctx::prefab(world, e).map(|i| i.id) else { return false };
    let physics = world.resource::<Physics>();
    touches(&physics.world, &physics.library, &f.collides, prefab, at, &ignore)
}
