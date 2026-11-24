//! Bodies vanilla had at rest when the window opened (tools/replay `rest_pins.rs`): no
//! `EntityPosition` in the window on any connection, and one connection subscribed to the body the
//! whole window. Such a body's `NetworkPositionTick` was past the stop tail, so it starts
//! unchanged; ours' boot would otherwise run 7 `TransformChanged`s that drop the NetCache vanilla
//! kept. A quiet body no connection watched the whole window stays on the boot path.

use std::collections::HashSet;

use bevy_ecs::prelude::*;
use serde::Deserialize;

/// `rsf.pins` `at_rest` and `rest_unproven`.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct RestPins {
    #[serde(default)]
    pub at_rest: HashSet<u64>,
    /// Quiet in vanilla, but no connection was subscribed the whole window.
    #[serde(default)]
    pub rest_unproven: HashSet<u64>,
}

/// Whether `e` is a pinned body vanilla had at rest at the window start.
pub fn at_rest(world: &World, e: Entity) -> bool {
    let Some(id) = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0) else { return false };
    let Some(pins) = world.get_resource::<crate::gather::pins::SpawnPins>() else { return false };
    if pins.rest.rest_unproven.contains(&id) {
        tracing::debug!(target: "rsf_server::validate", "body {id}: quiet in vanilla, no whole-window subscriber; starts changed");
    }
    pins.rest.at_rest.contains(&id)
}
