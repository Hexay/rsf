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
use crate::truth::bones::Pose;
use crate::weapons::world_object::Parented;

/// The bone a `Parented` child of `set_parent` sits on, in its parent's root space (its world
/// pose follows the parent through it: `entity::bounds::world_frame`).
#[derive(Component, Debug, Clone, Copy)]
pub struct BonePose(pub Pose);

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
    world.entity_mut(e).remove::<(Parented, SpawnedBy, Child, BonePose)>();
    crate::determinism::spawnlog::parented(world, e, parent);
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
            let (bone, at) = bone_pose(world, p, bone);
            let frame = [local(ppos, prot), local(at.pos, at.rot)];
            let (local_pos, local_rot) = if world_stays {
                let lp = inverse_transform_point(&frame, pos);
                (lp, local_for_world(&[frame[0], frame[1], local(lp, rot)], rot))
            } else {
                (lp, lr)
            };
            let chain = [frame[0], frame[1], local(local_pos, local_rot)];
            set_pose(world, e, world_position(&chain), world_rotation(&chain));
            world.entity_mut(e).insert((Parented { parent: p, bone, local_pos, local_rot }, SpawnedBy(p)));
            if bone != 0 {
                world.entity_mut(e).insert(BonePose(at));
            }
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

/// The bone `SetParent` attaches to and its pose in the parent's root space (truth bones.json):
/// 0 or a model-less parent is the root itself.
fn bone_pose(world: &mut World, parent: Entity, bone: u32) -> (u32, Pose) {
    let root = Pose { pos: PVec3::ZERO, rot: rsf_physics::Quat::IDENTITY };
    let Some(prefab) = world.get::<Networkable>(parent).map(|n| n.prefab_id).filter(|_| bone != 0) else { return (bone, root) };
    crate::truth::bones::get(world).0.get(&prefab).map_or((bone, root), |m| m.find(bone))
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
