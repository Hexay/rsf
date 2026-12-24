//! Parented entities whose colliders vanilla keeps on the parent's Rigidbody: a vehicle module's
//! are compound shapes of its car (`BaseModularVehicle`), so they stand at the module's world
//! pose and move with the car, the ones its conditionals switch off left out
//! (`vehicle::conditionals`; without truth vehiclemodules.json modules get none). Other
//! parented children get none (CHILDREN.md).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::bounds::{instantiate_rotation, parent_entity, world_frame};
use super::{Networkable, Transform};
use crate::truth::Prefabs;

const BODY_CHILDREN: &[&str] = &["BaseVehicleModule"];

/// A parented entity whose colliders stand at its world pose ([`pose`]).
#[derive(Component, Debug, Clone, Copy)]
pub struct BodyChild;

/// The [`BodyChild`]ren whose colliders follow this entity's.
#[derive(Component, Debug, Default)]
pub struct BodyChildren(Vec<Entity>);

fn carried(world: &World, e: Entity) -> bool {
    if !world.contains_resource::<crate::vehicle::conditionals::data::ModuleData>() {
        return false;
    }
    let prefab = world.get::<Networkable>(e).map(|n| n.prefab_id);
    let info = prefab.and_then(|p| world.get_resource::<Prefabs>()?.get(p));
    info.is_some_and(|i| BODY_CHILDREN.iter().any(|t| i.is(t)))
}

/// Where `e`'s colliders stand: a body child's world pose, else its `Transform`.
pub fn pose(world: &World, e: Entity) -> (Vec3, Quat) {
    if world.get::<BodyChild>(e).is_some() {
        return world_frame(world, e);
    }
    (world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position.into()), instantiate_rotation(world, e))
}

/// `parent`'s live body children.
pub fn body_children(world: &World, parent: Entity) -> Vec<Entity> {
    let kids = world.get::<BodyChildren>(parent).map(|b| b.0.as_slice()).unwrap_or_default();
    kids.iter().copied().filter(|&k| world.get_entity(k).is_ok()).collect()
}

/// A parented `child` of a carried type: marked, registered with its parent, its colliders added,
/// then its car's conditionals refreshed.
pub fn add(world: &mut World, child: Entity) {
    let Some(parent) = register(world, child) else { return };
    super::colliders::add_colliders(world, child);
    crate::vehicle::conditionals::refresh_car(world, parent);
}

/// [`add`] for a child that got its colliders as a root and was parented after (`SetParent`): they join the
/// parent's body. Its conditionals are left to `ModuleEntityAdded`.
pub fn adopt(world: &mut World, child: Entity) {
    if register(world, child).is_some() {
        super::colliders::rebuild_colliders(world, child);
    }
}

/// Marks `child` and puts it on its parent's list; the parent, unless it isn't carried or was registered before.
fn register(world: &mut World, child: Entity) -> Option<Entity> {
    let parent = parent_entity(world, child).filter(|_| carried(world, child))?;
    if world.get::<BodyChild>(child).is_some() {
        return None;
    }
    world.entity_mut(child).insert(BodyChild);
    match world.get_mut::<BodyChildren>(parent) {
        Some(mut b) => b.0.push(child),
        None => {
            world.entity_mut(parent).insert(BodyChildren(vec![child]));
        }
    }
    Some(parent)
}

/// After `parent`'s colliders were placed: its body children's follow, and the world pose a `Parented` one
/// keeps in its `Transform`.
pub fn follow(world: &mut World, parent: Entity) {
    for k in body_children(world, parent) {
        if let Some((pos, rot)) = crate::children::parenting::world_pose(world, k) {
            crate::children::parenting::set_pose(world, k, pos, rot);
        }
        super::colliders::move_colliders(world, k);
    }
}

/// Restored body children (a save's records: parent links resolve once every record is in), in
/// net id order.
pub fn add_restored(world: &mut World) {
    let mut es: Vec<(u64, Entity)> = world
        .query_filtered::<(Entity, &Networkable), Without<super::colliders::EntityColliders>>()
        .iter(world)
        .map(|(e, n)| (n.id.0, e))
        .collect();
    es.sort_unstable();
    for (_, e) in es {
        add(world, e);
    }
}
