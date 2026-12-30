//! `PlayerHelicopter`'s forces and wheels on a helicopter the PhysX scene simulates (`rsf.physx.rides`): with wheels as a
//! car (item_physics/physx/cars), without as a plain body (item_physics/physx/rides).
//! TODO(exact): the wheels have no tyre force: rsf-physx's vehicle.cpp has Unity's friction curves at stiffness 0 only, so
//! motor, brake and `SetWheelFrictionMultiplier` turn no wheel. `ProcessCollision` (crash damage) is not wired.

use bevy_ecs::prelude::*;
use rsf_physics::quat;
use rsf_unity::arr;
use rsf_vehicle::heli::Heli;
use rsf_vehicle::heli_move::{self, HeliBody, HeliTune};

use crate::item_physics::physx::{Scene, cars, push};

/// PxForceMode eFORCE
const FORCE: u32 = 0;
const GRAVITY_Y: f32 = -9.81;
const HANDBRAKE_TORQUE: f32 = 10_000.0;

fn tune(world: &World, e: Entity) -> Option<HeliTune> {
    super::prefab(world, e)?.fields.vehicle.as_ref()?.engine?.heli
}

/// Whether a wheeled helicopter's own wheels are in the scene.
pub fn has_wheels(world: &World, e: Entity) -> bool {
    super::car_px::fields(world, e).is_some_and(|f| !f.wheels.is_empty()) && tune(world, e).is_some()
}

/// Each `wheelCollider.isGrounded`; `None` for one the scene doesn't hold.
pub fn grounded_wheels(world: &World, e: Entity) -> Option<Vec<bool>> {
    let s = world.get_non_send::<Scene>()?;
    let c = s.cars.iter().find(|c| c.e == e)?;
    Some(c.hits.iter().zip(&c.enabled).map(|(h, &on)| on && h.in_air == 0).collect())
}

/// `TryWakeWheels` / `SleepWheels`
pub fn enable_wheels(world: &mut World, e: Entity, on: bool) {
    cars::with_car(world, e, |_, c| {
        for i in 0..c.enabled.len() {
            if c.enabled[i] != on {
                c.set_wheel_enabled(i, on);
            }
        }
    });
}

/// port: PlayerHelicopter.MovementUpdate — the wheels on the ground, then `BaseHelicopter.MovementUpdate` (`hover`).
#[crate::probe::hit]
pub fn movement_update(world: &mut World, e: Entity, h: &mut Heli, grounded: bool, hover: bool) {
    let (Some(t), Some(b)) = (tune(world, e), push::body(world, e)) else { return };
    let (pos, q) = crate::entity::bounds::world_frame(world, e);
    let up = arr::arr(q.rotate(rsf_physics::v3(0.0, 1.0, 0.0)));
    let relative = |world: &World, v: [f32; 3]| {
        let r = world.non_send::<Scene>().world.state(b.id).q;
        arr::arr(quat(r[0], r[1], r[2], r[3]).rotate(arr::vec3(v)))
    };
    if grounded {
        if has_wheels(world, e) {
            wheel_forces(world, e, h, &t);
        } else if let Some((force, torque, lift)) = heli_move::without_wheels(h, &t, up, b.mass, GRAVITY_Y) {
            let (force, torque) = (relative(world, force), relative(world, torque));
            add(world, b.id, force, torque);
            add(world, b.id, lift, [0.0; 3]);
        }
    }
    if !hover {
        return;
    }
    let ground = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(pos.x, pos.z));
    let body = HeliBody { up, y: pos.y, ground, mass: b.mass, gravity: GRAVITY_Y, dt: crate::item_physics::FIXED_DT };
    let f = heli_move::movement(h, &t, &body);
    if let Some(torque) = f.relative_torque {
        let torque = relative(world, torque);
        add(world, b.id, [0.0; 3], torque);
    }
    for force in f.forces {
        add(world, b.id, force, [0.0; 3]);
    }
}

fn add(world: &mut World, id: u32, force: [f32; 3], torque: [f32; 3]) {
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.world.add_force_torque(id, force, torque, FORCE);
    }
}

/// port: PlayerHelicopter.ApplyWheelForce for each grounded wheel.
#[crate::probe::hit]
fn wheel_forces(world: &mut World, e: Entity, h: &Heli, t: &HeliTune) {
    let on = crate::base::flags::has(world, e, crate::base::flags::ON);
    let (gas, brake, turning) = heli_move::wheel_scales(h, on);
    let steering: Vec<bool> = super::car_px::fields(world, e).map(|f| f.wheels.iter().map(|w| w.0.steer_wheel).collect()).unwrap_or_default();
    let grounded = grounded_wheels(world, e).unwrap_or_default();
    cars::with_car(world, e, |_, c| {
        for (i, control) in c.controls.iter_mut().enumerate().filter(|(i, _)| grounded.get(*i) == Some(&true)) {
            let turn = if steering.get(i) == Some(&true) { turning } else { 0.0 };
            *control = (gas * t.motor_force, brake * t.brake_force, 45.0 * turn);
        }
    });
}

/// port: PlayerHelicopter.ApplyHandbrake — past its `IsGrounded`.
/// TODO(exact): `SleepWheels` 0.1 s later; the next step's `Reserved7` does it here.
#[crate::probe::hit]
pub fn handbrake(world: &mut World, e: Entity, h: &mut Heli, now: f32) {
    let Some(b) = push::body(world, e) else { return };
    let state = world.non_send::<Scene>().world.state(b.id);
    if state.sleeping == 1 {
        return;
    }
    cars::with_car(world, e, |_, c| {
        for (motor, brake, _) in &mut c.controls {
            (*motor, *brake) = (0.0, HANDBRAKE_TORQUE);
        }
    });
    if heli_move::handbrake_sleeps(h, state.v, now)
        && let Some(mut s) = world.get_non_send_mut::<Scene>()
    {
        s.world.sleep(b.id);
    }
}
