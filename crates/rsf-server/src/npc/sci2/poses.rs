//! Scientists' poses for the world check (`tests/npc_world_sci2.rs`), when the resource is
//! installed.

use bevy_ecs::prelude::*;

use crate::entity::Transform;

#[derive(Resource, Default)]
pub struct Sci2Poses {
    /// (det frame, net id, position) after each scientist's tick.
    pub ticks: Vec<(u64, u64, [f32; 3])>,
    /// (net id, position) where each brain attached.
    pub spawns: Vec<(u64, [f32; 3])>,
}

pub(super) fn spawned(world: &mut World, uid: u64, p: [f32; 3]) {
    if let Some(mut r) = world.get_resource_mut::<Sci2Poses>() {
        r.spawns.push((uid, p));
    }
}

/// The sleepers' poses: out of the queue, they have no turn to record.
pub(super) fn record_sleeping(world: &mut World) {
    if !world.contains_resource::<Sci2Poses>() {
        return;
    }
    let asleep: Vec<(Entity, u64)> =
        world.query::<(Entity, &super::Sci2Brain, &crate::entity::Networkable)>().iter(world).filter(|(_, b, _)| b.sleeping).map(|(e, _, n)| (e, n.id.0)).collect();
    for (e, uid) in asleep {
        record(world, e, uid);
    }
}

pub(super) fn record(world: &mut World, e: Entity, uid: u64) {
    let frame = crate::npc::poses::det_frame(world);
    let Some(p) = world.get::<Transform>(e).map(|t| t.position) else { return };
    if let Some(mut r) = world.get_resource_mut::<Sci2Poses>() {
        r.ticks.push((frame, uid, [p.x, p.y, p.z]));
    }
}
