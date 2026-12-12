//! A seed `Planner.DoBuild` plants in a planter: `SetParent(planter, worldPositionStays: true)`
//! after its Spawn (`AddChild`, then `OnParentChanging`), and the parent-local pose its network
//! form carries. The kill cascade and pickup checks see it as a `base::slots::Child`.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::{net_id, with_farm};
use crate::base::slots::Child;
use crate::entity::Transform;
use crate::entity::bounds::WorldTransform;
use crate::math::unity::{euler, euler_angles};

/// Whether `DoBuild` parents a `setSocketParent` deployable to `target`
/// (`SupportsChildDeployables`: the classes answering a plain `true`; building blocks are
/// `building::planner`'s).
// TODO: ContainerIOEntity / HarborProximityEntity (prefab field), DecayEntity (parent's ForceDeployableSetParent)
pub fn supports_child_deployables(world: &World, target_prefab: u32) -> bool {
    const TRUE: [&str; 14] = [
        "PlanterBox", "Workbench", "BaseOven", "BoxStorage", "BuildingPrivlidge", "Door", "DropBox", "EaselDeployable", "Fridge", "HitchTrough", "Locker",
        "VendingMachine", "BaseVehicleModule", "CargoShip",
    ];
    world.resource::<crate::truth::Prefabs>().get(target_prefab).is_some_and(|p| TRUE.iter().any(|c| p.is(c)))
}

/// port: BaseEntity.SetParent(BaseEntity,bool,bool) (entity, worldPositionStays: true) for a growable placed in a
/// planter — `AddChild`, then `GrowableEntity.OnParentChanging`.
#[crate::probe::hit]
pub fn set_parent(world: &mut World, e: Entity, parent: Entity) {
    let (Some(id), Some(pid)) = (net_id(world, e), net_id(world, parent)) else { return };
    crate::determinism::spawnlog::parented(world, e, Some(parent));
    world.entity_mut(e).insert((Child { parent: crate::entity::NetId(pid), bone: 0 }, WorldTransform));
    super::fertilizer::sync(world, parent);
    with_farm(world, |fm, env| {
        if !fm.growables.contains_key(&id) {
            return;
        }
        if let Some(p) = fm.planters.get_mut(&pid) {
            p.children.push(id);
        }
        rsf_farm::lifecycle::on_parent_changing(fm, env, id, Some(pid));
    });
}

/// `transform.localPosition` / `localRotation.eulerAngles` under the parent (`BaseEntity.Save`
/// for a parented entity).
pub fn local_pose(world: &World, e: Entity) -> Option<(PVec3, PVec3)> {
    let parent = crate::base::slots::parent_of(world, e)?;
    let tf = world.get::<Transform>(e)?;
    let pos = crate::parent::to_local(world, parent, tf.position.into());
    let (_, pq) = crate::parent::frame(world, parent);
    let rot = euler_angles(pq.conjugate().mul_native(euler(tf.rotation.into())));
    Some((pos, rot))
}
