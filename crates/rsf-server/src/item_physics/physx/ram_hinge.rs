//! What `BatteringRam`'s door code does to `doorRigidBody` and `doorJoint` (`vehicle::ram_door`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_unity::mathf::{approximately, lerp};
use rsf_unity::unity::transform::{world_position, world_rotation};

use super::Scene;
use super::car_door::Door;
use super::cars::with_car;
use crate::math::unity::magnitude;
use crate::vehicle::engine::Engine;
use crate::vehicle::push_action::Call;

/// `BatteringRam.idealBreakingForce`
const IDEAL_BREAKING_FORCE: f32 = 100_000.0;

/// What `DoorBusyTick` reads.
pub struct Swing {
    /// Seconds since the door last moved (`lastDoorMovingTime`).
    pub still: f32,
    /// `IsWheelGrounded(6) || IsWheelGrounded(7)`
    pub grounded: bool,
    /// `doorPhysicsHinge.localRotation.eulerAngles.x`
    pub angle: f32,
}

/// Whether vehicles have a Rigidbody at all.
pub fn simulated(world: &World) -> bool {
    world.get_non_send::<Scene>().is_some()
}

fn with_door<R>(world: &mut World, ram: Entity, f: impl FnOnce(&mut rsf_physx::World, &mut Door) -> R) -> Option<R> {
    with_car(world, ram, |px, c| c.door.as_mut().map(|d| f(px, d))).flatten()
}

/// `doorJoint.useSpring`: the twist drive, then both bodies woken (UnityPlayer 0xd64110).
fn use_spring(world: &mut World, ram: Entity, on: bool) {
    with_car(world, ram, |px, c| {
        let Some(d) = c.door.as_mut() else { return };
        d.joint.set_twist_drive(on.then_some((d.hinge.spring, d.hinge.damper)));
        for (id, kinematic) in [(d.id, d.kinematic), (c.id, c.kinematic)] {
            if !kinematic {
                px.wake(id);
            }
        }
    });
}

/// `OpenDoor`'s part; a door not in the scene yet gets it as it joins (`cars::sync`).
pub fn open(world: &mut World, ram: Entity) {
    let now = crate::determinism::start::time(world);
    let chain = crate::vehicle::ballista::pose::entity_chain(world, ram);
    let Some(mass) = world.get::<Engine>(ram).map(|en| en.0.car.body.mass) else { return };
    let Some(Some(door)) = with_door(world, ram, |px, d| {
        px.unity_set_mass(d.id, 100.0);
        d.moving_at = now;
        (!d.kinematic).then_some(super::push::Pushed { id: d.id, mass: 100.0 })
    }) else {
        return;
    };
    let down = world_rotation(&chain).rotate(Vec3::UP) * -1.0;
    super::push::apply(world, &door, &[Call::ForceAt(down * mass * 1.5, world_position(&chain) + Vec3::UP * 2.0)]);
    use_spring(world, ram, false);
}

/// `CloseDoor`'s part; the spring's target stays 0.
pub fn close(world: &mut World, ram: Entity) {
    let now = crate::determinism::start::time(world);
    use_spring(world, ram, true);
    with_door(world, ram, |_, d| d.moving_at = now);
    if let Some(p) = world.get_mut::<Engine>(ram).and_then(|en| en.into_inner().0.car.physics.as_mut()) {
        p.last_moving_time = now;
    }
}

/// `OnDoorClosed`'s part.
pub fn latch(world: &mut World, ram: Entity) {
    with_door(world, ram, |px, d| {
        px.unity_set_mass(d.id, 1000.0);
        d.set_break(IDEAL_BREAKING_FORCE * 4.0);
    });
}

/// None while the scene doesn't hold the ram.
pub fn swing(world: &mut World, ram: Entity) -> Option<Swing> {
    let now = crate::determinism::start::time(world);
    let (still, angle) = with_door(world, ram, |px, d| {
        let st = px.state(d.id);
        if [st.w, st.v].into_iter().any(|[x, y, z]| magnitude(rsf_physics::v3(x, y, z)) > 1.0) {
            d.moving_at = now;
        }
        d.levels.last().map(|l| (now - d.moving_at, rsf_unity::unity::euler_angles(l.rotation).x))
    })??;
    let wheels = world.get::<Engine>(ram)?.0.car.physics.as_ref().map(|p| [6, 7].map(|i| p.wheels.get(i).is_some_and(|w| w.is_grounded)));
    Some(Swing { still, grounded: wheels.is_some_and(|w| w.contains(&true)), angle })
}

/// A door torn off its hinge.
pub struct Torn {
    pub position: Vec3,
    pub rotation: rsf_physics::Quat,
    pub velocity: Vec3,
    pub spin: Vec3,
}

/// Where the door is once a step's force broke its joint (`doorJoint == null`).
pub fn torn(world: &mut World, ram: Entity) -> Option<Torn> {
    let mut chain = crate::vehicle::ballista::pose::entity_chain(world, ram);
    with_door(world, ram, |px, d| {
        d.joint.broken().then(|| {
            chain.extend(&d.levels);
            let st = px.state(d.id);
            let v = |[x, y, z]: [f32; 3]| rsf_physics::v3(x, y, z);
            Torn { position: world_position(&chain), rotation: world_rotation(&chain), velocity: v(st.v), spin: v(st.w) }
        })
    })?
}

/// False once there is nothing left to do: no joint, or its break force is the ideal one.
pub fn move_to_normal_break_force(world: &mut World, ram: Entity) -> bool {
    with_door(world, ram, |_, d| {
        let more = !approximately(d.break_force, IDEAL_BREAKING_FORCE);
        if more {
            d.set_break(lerp(d.break_force, IDEAL_BREAKING_FORCE, crate::item_physics::FIXED_DT * 10.0));
        }
        more
    })
    .unwrap_or(false)
}
