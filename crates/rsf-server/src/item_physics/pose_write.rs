//! A body's world pose written into its entity.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use crate::entity::Transform;
use crate::entity::bounds::StoredRotation;

/// (position, euler rotation) as last written back.
pub type Pose = (Vec3, Vec3);

/// The pose `(p, q)` into `e`'s Transform when it moved: its position tick marked and colliders moved. The pose
/// written, if any.
pub fn write(world: &mut World, e: Entity, p: Vec3, q: Quat) -> Option<Pose> {
    let stored = StoredRotation::new(q);
    let pos = crate::math::Vec3::new(p.x, p.y, p.z);
    // a turn under the euler angles' resolution still changes the quaternion
    let turned = world.get::<StoredRotation>(e) != Some(&stored);
    let moved = world.get::<Transform>(e).is_some_and(|t| t.position != pos || t.rotation != stored.euler || turned);
    if !moved {
        return None;
    }
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = pos;
        tf.rotation = stored.euler;
    }
    world.entity_mut(e).insert(stored);
    if let Some(mut tick) = world.get_mut::<crate::item_physics::net_position::PositionTick>(e) {
        tick.changed = true;
    }
    crate::entity::colliders::move_colliders(world, e);
    Some((pos.into(), stored.euler.into()))
}
