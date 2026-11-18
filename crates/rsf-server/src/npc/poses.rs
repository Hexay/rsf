//! Each `BaseEntity.NetworkPositionTick` invoke's pose by entity type, for the world check's
//! per-type report (`tests/npc_world_sci2.rs`), when the resource is installed.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;

use crate::entity::{Networkable, Transform};

/// (det frame, net id, position) per `GetType().Name`.
#[derive(Resource, Default)]
pub struct TickPoses(pub BTreeMap<String, Vec<(u64, u64, [f32; 3])>>);

/// The frame number det-invokes.txt rows carry.
pub fn det_frame(world: &World) -> u64 {
    let start = world.get_resource::<crate::determinism::start::StartFrame>().map_or(0, |s| s.frame);
    world.resource::<crate::sim::SimTime>().frame.saturating_sub(start)
}

pub const NPT: &str = "BaseEntity.NetworkPositionTick";

/// The frame's due NetworkPositionTick senders' poses, taken before `DoTick` runs any invoke as
/// det-invokes.txt's are (tools/tap `InvokeLog`).
pub fn record_due(world: &mut World, due: &[Entity]) {
    let f = det_frame(world);
    let mut rows = Vec::new();
    for &e in due {
        let (Some(n), Some(t)) = (world.get::<Networkable>(e), world.get::<Transform>(e)) else { continue };
        let Some(info) = world.resource::<crate::truth::Prefabs>().get(n.prefab_id) else { continue };
        rows.push((info.type_name.clone(), (f, n.id.0, [t.position.x, t.position.y, t.position.z])));
    }
    let mut r = world.resource_mut::<TickPoses>();
    for (ty, row) in rows {
        r.0.entry(ty).or_default().push(row);
    }
}
