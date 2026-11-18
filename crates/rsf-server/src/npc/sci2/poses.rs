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

pub(super) fn record(world: &mut World, e: Entity, uid: u64) {
    let start = world.get_resource::<crate::determinism::start::StartFrame>().map_or(0, |s| s.frame);
    let frame = world.resource::<crate::sim::SimTime>().frame.saturating_sub(start);
    let Some(p) = world.get::<Transform>(e).map(|t| t.position) else { return };
    if let Some(mut r) = world.get_resource_mut::<Sci2Poses>() {
        r.ticks.push((frame, uid, [p.x, p.y, p.z]));
    }
}
