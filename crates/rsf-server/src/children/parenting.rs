//! A plugin's `BaseEntity.SetParent` on a non-player entity (players: `parent::set_parent`). The child
//! carries `Parented` (snapshot = parent + local pose, `Transform` = world pose) and dies with its
//! parent (`SpawnedBy`, BaseEntity.OnParentRemoved's `Kill`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::SpawnedBy;
use crate::base::slots::Child;
use crate::entity::groups::switch_group;
use crate::entity::network::{send_network_group_change, send_network_update_immediate};
use crate::entity::saved::Restored;
use crate::entity::{Networkable, NetworkDirty, Transform};
use crate::math::unity::transform::{inverse_transform_point, local, local_for_world, world_position, world_rotation};
use crate::math::unity::{euler, euler_angles};
use crate::weapons::world_object::Parented;

/// port: BaseEntity.SetParent(entity, boneID, worldPositionStays, sendImmediate) — a bone is the
/// parent's own transform (bone poses are not known here); no `OnParentChanging` overrides, and
/// children's own updates are not resent.
#[crate::probe::hit]
pub fn set_parent(world: &mut World, e: Entity, parent: Option<Entity>, bone: u32, world_stays: bool, send_immediate: bool) {
    if parent.is_some_and(|p| p == e || has_ancestor(world, p, e)) {
        return;
    }
    let Some((pos, rot)) = pose(world, e) else { return };
    let old = world.get::<Parented>(e).copied();
    // Without worldPositionStays the local pose is kept: the old local one, or the world pose of a root.
    let (lp, lr) = match old {
        Some(o) if !world_stays => (o.local_pos, o.local_rot),
        _ => (pos, rot),
    };
    world.entity_mut(e).remove::<(Parented, SpawnedBy, Child)>();
    let group = match parent.and_then(|p| Some((p, pose(world, p)?))) {
        None => {
            if let Some(mut r) = world.get_mut::<Restored>(e) {
                r.0.parent = None;
            }
            if !world_stays {
                set_pose(world, e, lp, lr);
            }
            crate::entity::regroup::grid_group(world, e)
        }
        Some((p, (ppos, prot))) => {
            let root = local(ppos, prot);
            let (local_pos, local_rot) = if world_stays {
                let lp = inverse_transform_point(&[root], pos);
                (lp, local_for_world(&[root, local(lp, rot)], rot))
            } else {
                (lp, lr)
            };
            let chain = [root, local(local_pos, local_rot)];
            set_pose(world, e, world_position(&chain), world_rotation(&chain));
            world.entity_mut(e).insert((Parented { parent: p, bone, local_pos, local_rot }, SpawnedBy(p)));
            match world.get::<Networkable>(p).and_then(|n| n.group) {
                Some(g) => g,
                None => crate::entity::regroup::grid_group(world, e),
            }
        }
    };
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
    }
    if send_immediate {
        send_network_update_immediate(world, e);
    } else {
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// BaseEntity.HasChild from the other side: `a` is above `e`.
fn has_ancestor(world: &World, e: Entity, a: Entity) -> bool {
    let mut at = super::parent_of(world, e);
    for _ in 0..64 {
        match at {
            Some(p) if p == a => return true,
            Some(p) => at = super::parent_of(world, p),
            None => return false,
        }
    }
    false
}

fn pose(world: &World, e: Entity) -> Option<(PVec3, rsf_physics::Quat)> {
    let tf = world.get::<Transform>(e)?;
    Some((tf.position.into(), euler(tf.rotation.into())))
}

fn set_pose(world: &mut World, e: Entity, pos: PVec3, rot: rsf_physics::Quat) {
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = pos.into();
        tf.rotation = euler_angles(rot).into();
    }
}
