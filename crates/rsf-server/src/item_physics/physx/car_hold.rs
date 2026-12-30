//! A car's actor held by a car lift (`vehicle::modular_car::lift_hold`); research/vehicles/wheelcollider.md § Kinematic.

use bevy_ecs::prelude::*;

use super::cars::with_car;

/// `rigidBody.isKinematic = on`: a change creates each attached WheelCollider anew, its suspension without a last
/// compression; a body made dynamic again starts at rest and awake.
pub fn set_kinematic(world: &mut World, e: Entity, on: bool) {
    with_car(world, e, |px, c| {
        if c.kinematic != on {
            c.veh.rest();
        }
        c.kinematic = on;
        px.set_kinematic(c.id, on);
        if !on {
            px.wake(c.id);
        }
    });
}

/// `rigidBody.WakeUp()` on a car that sleeps.
pub fn wake(world: &mut World, e: Entity) {
    with_car(world, e, |px, c| {
        if !c.kinematic && px.state(c.id).sleeping == 1 {
            px.wake(c.id);
        }
    });
}
