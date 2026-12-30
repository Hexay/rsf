//! A car's actor held by a car lift (`vehicle::modular_car::lift_hold`) and its wheels switched on and off;
//! research/vehicles/wheelcollider.md § Kinematic.

use bevy_ecs::prelude::*;

use super::cars::{CarPx, with_car};

impl CarPx {
    /// `wheelCollider.enabled = on`: a body's last wheel switched off frees its vehicle, the next one on makes a new one.
    pub fn set_wheel_enabled(&mut self, wheel: usize, on: bool) {
        let root = self.root_wheels();
        let of_body = if wheel < root { 0..root } else { root..self.enabled.len() };
        let had_vehicle = self.enabled[of_body.clone()].contains(&true);
        let Some(x) = self.enabled.get_mut(wheel) else { return };
        *x = on;
        let has_vehicle = self.enabled[of_body].contains(&true);
        let veh = match self.door.as_mut().filter(|_| wheel >= root) {
            Some(d) => &mut d.veh,
            None => &mut self.veh,
        };
        match (had_vehicle, has_vehicle) {
            (true, false) => veh.free_state(),
            (false, true) => veh.renew(),
            _ => {}
        }
    }
}

/// `rigidBody.isKinematic = on`: the vehicle and its state stay; a body made dynamic again is awake.
pub fn set_kinematic(world: &mut World, e: Entity, on: bool) {
    with_car(world, e, |px, c| {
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
