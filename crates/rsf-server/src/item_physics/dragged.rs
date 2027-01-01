//! A body something else moves from a fixed-time action, before the step that simulates it.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::{ItemBody, Shape, net_position::PositionTick};
use crate::entity::Transform;

/// `rigidbody.MovePosition(to)`, `linearVelocity = angularVelocity = zero`; a sleeping body wakes.
/// `shape`: the sphere's, whose body is gone once asleep.
pub fn move_position(world: &mut World, e: Entity, to: Vec3, shape: Shape) {
    #[cfg(feature = "physx")]
    if super::physx::takes(world, e) {
        let q = super::physx::live_pose(world, e).map_or_else(|| crate::entity::bounds::rotation_of(world, e), |(_, q)| q);
        super::physx::stop_at(world, e, to, q);
        return;
    }
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = to.into();
    }
    if let Some(mut tick) = world.get_mut::<PositionTick>(e) {
        tick.changed = true;
    }
    let Shape { radius, offset, drag } = shape;
    world.entity_mut(e).insert(ItemBody { velocity: Vec3::ZERO, radius: Some(radius), offset, drag, resting: 0.0, touching: false });
}
