//! A seat mounted on a bone (a horse's saddles): the local position it keeps, and that it follows the bone.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::parenting::{BonePose, bone_pose, world_pose};
use super::templates::{ChildDef, Reparent};
use crate::entity::{Networkable, Transform};
use crate::math::unity::transform::{self, Local};
use crate::truth::bones::Bones;
use crate::weapons::world_object::{Parented, euler_of};

/// A fresh `Parented` seat on a bone takes the bone's rest pose, so its world pose is its vehicle's from now on.
/// TODO(exact): the horse's Animator moves the bone.
pub fn follow_bone(world: &mut World, seat: Entity, d: &ChildDef) {
    if !matches!(d.reparent, Some(Reparent::BoneSeat(_))) {
        return;
    }
    let Some(p) = world.get::<Parented>(seat).copied() else { return };
    let at = bone_pose(world, p.parent, p.bone).1;
    world.entity_mut(seat).insert(BonePose(at));
    if let Some((pos, rot)) = world_pose(world, seat) {
        world.entity_mut(seat).insert(Transform { position: pos.into(), rotation: euler_of(rot).into() });
    }
}

/// port: BaseVehicle.SpawnMountPoint — a bone mount: created in the world at `FindBone(bone).position +
/// TransformDirection(mount.pos)`, then `SetParent(this, bone, worldPositionStays: true)`. `None` when
/// bones.json lacks the bone's chain. `parent`: the vehicle's root pose.
/// TODO(exact): the Model's own transform is taken as the root's direct child.
#[crate::probe::hit]
pub fn bone_seat_local(world: &World, vehicle: Entity, parent: Local, bone: u32, offset: Vec3) -> Option<Vec3> {
    let model = world.get_resource::<Bones>()?.0.get(&world.get::<Networkable>(vehicle)?.prefab_id)?.model;
    let model = Local { position: model.pos, rotation: model.rot, scale: Vec3::ONE };
    let nodes = crate::determinism::place::bone_nodes(world, vehicle, bone);
    if nodes.is_empty() {
        return None;
    }
    let chain: Vec<Local> = std::iter::once(parent).chain(nodes.into_iter().map(|(_, l)| l.unwrap_or(model))).collect();
    let at = transform::world_position(&chain) + transform::transform_direction(&[parent], offset);
    Some(transform::inverse_transform_point(&chain, at))
}
