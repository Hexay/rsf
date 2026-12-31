//! A car's actor held by a car lift (`vehicle::modular_car::lift_hold`) and its wheels switched on and off;
//! research/vehicles/wheelcollider.md § Kinematic.

use bevy_ecs::prelude::*;

use super::cars::{CarPx, store_mass, with_car};
use crate::vehicle::engine::Engine;

impl CarPx {
    /// A rebuilt body stays kinematic and as far from sleep as the old one (`World::kinematic_settling`): in vanilla a
    /// module's colliders join the same actor.
    /// TODO(exact): join the shapes to the actor. Rebuilt in the step it falls asleep, it reads awake at its next sleep.
    pub(super) fn keep_kinematic(&mut self, px: &mut rsf_physx::World, settling: u32) {
        if !self.kinematic {
            self.kinematic = true;
            px.set_kinematic(self.id, true);
        }
        px.set_kinematic_settling(self.id, settling);
    }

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
        if let Some(d) = self.door.as_mut().filter(|_| on && wheel >= root) {
            d.configure_substeps();
        }
    }
}

/// `rigidBody.isKinematic = on`: the vehicle and its state stay; a body made dynamic again is awake.
pub fn set_kinematic(world: &mut World, e: Entity, on: bool) {
    with_car(world, e, |px, c| {
        c.kinematic = on;
        px.set_kinematic(c.id, on);
    });
    if !on {
        take_held_mass(world, e);
        with_car(world, e, |px, c| px.wake(c.id));
    }
}

/// The mass round of `isKinematic = false`, which `Car::body` has run: into the actor only if something joined or left the
/// held car, as an unchanged frame leaves no trace (wheelcollider.md § Kinematic).
fn take_held_mass(world: &mut World, e: Entity) {
    let Some(body) = world.get::<Engine>(e).map(|en| en.0.car.body.clone()) else { return };
    let (q, p, i) = (body.cmass.q, body.cmass.p, body.inertia());
    let frame = ([i.x, i.y, i.z], [p.x, p.y, p.z, q.x, q.y, q.z, q.w]);
    let held = with_car(world, e, |px, c| px.mass_frame(c.id));
    if held.is_some_and(|m| (m.inertia, m.com_pose) != frame) {
        store_mass(world, e, &body, true);
    }
}

/// `rigidBody.WakeUp()` on a car that sleeps.
pub fn wake(world: &mut World, e: Entity) {
    with_car(world, e, |px, c| {
        if !c.kinematic && px.state(c.id).sleeping == 1 {
            px.wake(c.id);
        }
    });
}
