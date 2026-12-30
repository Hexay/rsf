//! What `DroppedItem.CheckValidPosition` (`item_physics::valid_position`) reads and sets on an item's Rigidbody.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, quat, v3};

use super::{PhysxBody, Scene};

pub fn has_body(world: &World, e: Entity) -> bool {
    matches!(world.get::<PhysxBody>(e), Some(PhysxBody::Pending { .. } | PhysxBody::Live { .. }))
}

/// `e`'s transform as its last step left it, its quaternion unrounded.
pub fn live_pose(world: &World, e: Entity) -> Option<(Vec3, Quat)> {
    let Some(&PhysxBody::Live { id, .. }) = world.get::<PhysxBody>(e) else { return None };
    let st = world.get_non_send::<Scene>()?.world.state(id);
    let q = st.transform_q();
    Some((v3(st.p[0], st.p[1], st.p[2]), quat(q[0], q[1], q[2], q[3])))
}

/// `transform.localPosition`/`localRotation` assigned and both velocities zeroed.
pub fn stop_at(world: &mut World, e: Entity, p: Vec3, q: Quat) {
    let body = match world.get::<PhysxBody>(e) {
        Some(&PhysxBody::Live { id, .. }) => {
            let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
            s.world.set_body_pose(id, [p.x, p.y, p.z, q.x, q.y, q.z, q.w], true);
            s.world.set_velocity(id, [0.0; 3], [0.0; 3]);
            PhysxBody::Live { id, asleep: false }
        }
        Some(&PhysxBody::Pending { asleep, .. }) => PhysxBody::Pending { v: [0.0; 3], w: [0.0; 3], asleep },
        _ => return,
    };
    world.entity_mut(e).insert(body);
}
