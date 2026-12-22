//! The local position a seat mounted on a bone keeps (a horse's saddles).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use crate::entity::Networkable;
use crate::math::unity::transform::{self, Local};
use crate::truth::bones::Bones;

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
