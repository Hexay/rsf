//! Writing a brain's pose back to its entity after the tick.

use bevy_ecs::prelude::*;

use crate::entity::groups::switch_group;
use crate::entity::network::{send_network_group_change, send_network_update_position};
use crate::entity::regroup::grid_group;
use crate::entity::{Networkable, Transform, colliders};
use crate::math::Vec3;

/// A pose as `Transform`'s position and euler rotation.
pub(super) fn transform_of((p, q): ([f32; 3], [f32; 4])) -> (Vec3, Vec3) {
    let r = crate::math::unity::euler_angles(rsf_physics::quat(q[0], q[1], q[2], q[3]));
    (Vec3::new(p[0], p[1], p[2]), Vec3::new(r.x, r.y, r.z))
}

/// The agent moved the owner: transform, colliders, its grid group, `SendNetworkUpdate_Position`.
pub(super) fn place(world: &mut World, e: Entity, pose: ([f32; 3], [f32; 4])) {
    let (pos, rot) = transform_of(pose);
    let Some(mut tf) = world.get_mut::<Transform>(e) else { return };
    if tf.position == pos && tf.rotation == rot {
        return;
    }
    tf.position = pos;
    tf.rotation = rot;
    // TransformChanged's InvalidateNetworkCache, save cache half; NetCache drops at the tick (position_net::transform_changed)
    if let Some(n) = world.get::<Networkable>(e) {
        super::livestock_save_cache::cleared(world.id(), n.id.0);
    }
    colliders::move_colliders(world, e);
    let group = grid_group(world, e);
    let was = world.get::<Networkable>(e).and_then(|n| n.group);
    if was != Some(group) && switch_group(world, e, group) && was.is_some() {
        send_network_group_change(world, e);
    }
    send_network_update_position(world, e);
}
