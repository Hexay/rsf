//! A root entity's own movement code assigning `transform.position` / `rotation`. Vanilla runs with
//! `autoSyncTransforms` on, so the next physics query already sees its colliders, and those of what is
//! parented to it, at the new pose: AntiHack's ground probe under a rider, a gun's trace past its hull.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::Transform;
use super::bounds::StoredRotation;
use super::child_colliders::BodyChild;
use super::colliders::{EntityColliders, EntityTriggers, move_colliders};
use super::networkable_port::NetChildren;
use super::player::Player;

/// `e`'s pose into its transform; its colliders and its children's follow when it moved (returned).
/// `rot` is a stored rotation: storing it again isn't idempotent (ulps).
pub fn write(world: &mut World, e: Entity, pos: PVec3, rot: Quat) -> bool {
    let stored = StoredRotation { q: rot, euler: crate::math::unity::euler_angles(rot).into() };
    let moved = world.get::<StoredRotation>(e).is_none_or(|r| r.q != rot)
        || world.get::<Transform>(e).is_some_and(|t| PVec3::from(t.position) != pos);
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = pos.into();
        tf.rotation = stored.euler;
    }
    world.entity_mut(e).insert(stored);
    if moved {
        move_colliders(world, e);
        carry(world, e);
    }
    moved
}

/// `transform.position = pos` on any entity, its rotation left alone; its colliders and its children's follow.
/// TODO(exact): a saved child (no `Parented`) keeps a parent-local `Transform`, `pos` lands in it as it is.
pub fn assign_position(world: &mut World, e: Entity, pos: PVec3) {
    if crate::children::parenting::set_world_position(world, e, pos).is_none() {
        let Some(mut tf) = world.get_mut::<Transform>(e) else { return };
        tf.position = pos.into();
    }
    move_colliders(world, e);
    carry(world, e);
}

/// The colliders of what is parented under `root` follow it, parents first. Players follow in
/// `parent::follow`, body children in `move_colliders`.
/// TODO(exact): a saved child (`Restored`'s parent, no `Parented`) keeps its colliders where it loaded.
pub fn carry(world: &mut World, root: Entity) {
    for c in under(world, root) {
        let own = world.get::<Player>(c).is_some() || world.get::<BodyChild>(c).is_some();
        let solid = world.get::<EntityColliders>(c).is_some() || world.get::<EntityTriggers>(c).is_some();
        if !own
            && solid
            && let Some((pos, rot)) = crate::children::parenting::world_pose(world, c)
        {
            crate::children::parenting::set_pose(world, c, pos, rot);
            move_colliders(world, c);
        }
    }
}

/// Every entity parented under `root`, a parent before its children.
pub fn under(world: &World, root: Entity) -> Vec<Entity> {
    let kids = |e: Entity| world.get::<NetChildren>(e).map(|c| c.0.as_slice()).unwrap_or_default();
    let mut all = kids(root).to_vec();
    let mut i = 0;
    while let Some(&e) = all.get(i) {
        all.extend(kids(e));
        i += 1;
    }
    all
}
