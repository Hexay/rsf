//! A replay's pinned helicopter (no `Engine`): its body's sleep by the engine path's own rule
//! (`rsf_vehicle::heli::wake_step`), fed from what a pinned body has: vanilla's `On` flag, the
//! pinned pose, the driver's held DUCK (`groundControl`) and ours' `IsGrounded` answer. A replay's
//! driver ticks steadily, so PilotInput's 0.5 s staleness reset is not modelled.

use bevy_ecs::prelude::*;

use crate::base::flags::{self, ON};
use crate::entity::player::Player;
use crate::entity::player::buttons::DUCK;
use crate::vehicle::track::Track;

/// `rigidBody.IsSleeping()` of a pinned heli; `None` unknown or not one.
pub fn is_sleeping(world: &World, e: Entity) -> Option<bool> {
    world.get::<Track>(e)?.4.is_sleeping()
}

/// A push's `WakeUp` + `AddForce`.
pub fn pushed(world: &mut World, e: Entity) {
    if let Some(mut t) = world.get_mut::<Track>(e) {
        t.4.add_force();
    }
}

/// One fixed step of PlayerHelicopter.VehicleFixedUpdate's sleep branches for pinned `e`.
pub fn fixed_step(world: &mut World, e: Entity, dt: f32) {
    let Some(lift_dot_max) = crate::vehicle::prefab(world, e)
        .filter(|i| i.is("PlayerHelicopter"))
        .and_then(|i| i.fields.vehicle.as_ref()?.engine.map(|f| f.lift_dot_max))
    else {
        return;
    };
    let on = flags::has(world, e, ON);
    let driver = crate::vehicle::base_vehicle::get_driver(world, e);
    let mut step = rsf_vehicle::heli::WakeStep { on, grounded: false, hover: false, lift: None, handbrake_grounded: false, dt };
    if on {
        let ground_control = driver.and_then(|d| world.get::<Player>(d)).is_some_and(|p| p.buttons.0 & DUCK != 0);
        step.grounded = super::ground::heli_grounded(world, e);
        step.hover = !ground_control || !step.grounded;
        if step.hover {
            let (pos, q) = crate::entity::bounds::world_frame(world, e);
            step.lift = Some((q.rotate(rsf_physics::v3(0.0, 1.0, 0.0)).y, pos.y));
        }
    } else if driver.is_none() && crate::vehicle::push::since_last_push(world, e) > 2.0 {
        step.handbrake_grounded = super::ground::heli_grounded(world, e);
    }
    if let Some(mut t) = world.get_mut::<Track>(e) {
        rsf_vehicle::heli::wake_step(&mut t.4, step, lift_dot_max);
    }
}
