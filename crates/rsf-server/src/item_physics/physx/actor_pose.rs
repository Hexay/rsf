//! What a simulated vehicle actor (`cars`, `rides`) shares with its entity: the join state from a live save, a
//! Transform moved elsewhere teleporting the actor, and the actor's pose written back.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use crate::entity::Transform;
use crate::entity::bounds::StoredRotation;

/// (position, euler rotation) as last written back.
pub type Pose = (Vec3, Vec3);

/// A live snapshot's vehicle vanilla had at rest: `Reserved7` (`DetermineIfStationary`) is the save's only trace of
/// `IsSleeping`; a booted save's bodies start awake.
pub fn saved_asleep(world: &World, e: Entity) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) && crate::base::flags::has(world, e, crate::base::flags::RESERVED7)
}

pub fn transform_pose(world: &World, e: Entity) -> Option<Pose> {
    world.get::<Transform>(e).map(|t| (t.position.into(), t.rotation.into()))
}

/// `e`'s actor pose (p xyz, q xyzw) from its Transform.
pub fn pose_of(world: &World, e: Entity) -> Option<[f32; 7]> {
    let (p, _) = transform_pose(world, e)?;
    let q = crate::entity::bounds::rotation_of(world, e);
    Some([p.x, p.y, p.z, q.x, q.y, q.z, q.w])
}

/// Per `(e, last pose)`, the Transform assigned since the last write-back and its actor pose (p xyz, q xyzw): the
/// caller teleports the actor there, waking it (Unity's transform sync).
pub fn moved(world: &World, actors: &[(Entity, Pose)]) -> Vec<Option<(Pose, [f32; 7])>> {
    actors
        .iter()
        .map(|&(e, last)| {
            let pose = transform_pose(world, e).filter(|p| *p != last)?;
            let q = crate::entity::bounds::rotation_of(world, e);
            Some((pose, [pose.0.x, pose.0.y, pose.0.z, q.x, q.y, q.z, q.w]))
        })
        .collect()
}

/// An awake actor's pose `(p, q)` into `e`'s Transform when it moved: its position tick marked and colliders moved.
/// The pose written, if any.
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

/// A syncPosition body's repeating `NetworkPositionTick` invoke, started once.
pub fn ensure_position_tick(world: &mut World, e: Entity, prefab: u32) {
    if world.get::<crate::item_physics::net_position::PositionTick>(e).is_none() {
        let tick = world.resource::<crate::truth::Prefabs>().get(prefab).and_then(|i| i.position_tick);
        let (rate, fixed) = tick.unwrap_or((crate::item_physics::net_position::RATE, false));
        crate::item_physics::net_position::start_with(world, e, rate, fixed);
    }
}
