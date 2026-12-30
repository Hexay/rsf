//! When the recording's shopkeepers ran `Greeting` (tools/replay `shop_runs::greetings`): its first delay and its
//! random are drawn in an unrecorded ServerInit, its runs are recorded.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::gather::pins::SpawnPins;

#[derive(Deserialize, Debug, Clone, Default)]
pub struct GreetingPins {
    /// Per keeper's net id (string keys: see `gather::pins::Full`), its runs on the pins' clock, ascending.
    #[serde(default)]
    greeting_runs: HashMap<String, Vec<f64>>,
}

/// Half of the shortest period (5 s, random at most 2): the run being served never counts as the next.
const SAME_RUN: f64 = 1.5;

/// The keeper's next recorded run, in seconds from now; `None` without one.
pub fn next_run(world: &World, keeper: Entity) -> Option<f32> {
    let now = crate::populate::pinned::clock(world)?;
    let id = crate::deployable::ctx::net_id(world, keeper).to_string();
    let runs = world.get_resource::<SpawnPins>()?.greetings.greeting_runs.get(&id)?;
    runs.iter().find(|&&t| t > now + SAME_RUN).map(|t| (t - now) as f32)
}
