//! What a catapult's arm and shot do to its Rigidbody in the PhysX scene.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use crate::item_physics::physx::{cars, push};
use crate::math::unity as u;
use crate::vehicle::push_action::{Call, Mode};

/// `animator.SetFloat("Reload", …)` with another value: the Animator turns the arm, solid colliders hang under it, and a
/// collider whose transform is assigned wakes its Rigidbody (docs/server/VEHICLES-SIEGE.md § Siege engines).
/// TODO(exact): the arm's shapes keep their prefab pose (its pose per value isn't dumped); vanilla wakes at the next
/// SyncTransforms.
pub(super) fn arm_moved(world: &mut World, e: Entity) {
    cars::with_car(world, e, |px, c| {
        if !c.kinematic {
            px.wake(c.id);
        }
    });
}

/// port: Catapult.FireRecoil
#[crate::probe::hit]
pub(super) fn fire_recoil(world: &mut World, e: Entity) {
    let Some(body) = push::body(world, e) else { return };
    let handbrake = cars::with_car(world, e, |_, c| c.controls.iter().all(|&(_, brake, _)| brake == 10000.0)).unwrap_or(false);
    let Some(com) = world.get::<crate::vehicle::engine::Engine>(e).map(|en| en.0.car.body.cmass.p) else { return };
    let (at, q) = crate::entity::bounds::world_frame(world, e);
    push::wake(world, e, &body);
    let forward = u::rotate(q, u::FORWARD);
    let normalized = u::normalized_v(u::project_on_plane(forward, u::rotate(q, Vec3::UP)));
    push::apply(world, &body, &[
        Call::Force(normalized * body.mass * if handbrake { 5.0 } else { 1.0 }, Mode::Impulse),
        Call::ForceAt(Vec3::UP * body.mass * 1.5, at + u::rotate(q, com) + forward * 1.0),
    ]);
}
