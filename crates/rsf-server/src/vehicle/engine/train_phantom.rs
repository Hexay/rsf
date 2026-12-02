//! Pinned, not ported: vanilla's unseen tunnel track users (unsaved workcarts or barricades alive
//! before the window), known only by the signals Red in the window's start and end saves
//! (tools/replay signal_pins.rs; data/pins.toml [none]). A pinned signal's sections hold a user.

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::entity::Networkable;
use crate::gather::pins::SpawnPins;

/// The end save's set takes over this long before it: a refresh every 1 ± 0.1 s, green only on
/// the second, and a yellow behind a red one refresh later.
const END_LEAD: f64 = 5.0;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SignalPins {
    #[serde(default)]
    pub red_start: Vec<u64>,
    #[serde(default)]
    pub red_end: Vec<u64>,
    /// The end save's time on the pins' clock.
    #[serde(default)]
    pub end_at: Option<f64>,
}

/// Whether a pinned user sits on signal `e`'s sections now.
pub fn occupied(world: &World, e: Entity) -> bool {
    let Some(p) = world.get_resource::<SpawnPins>() else { return false };
    let s = &p.vehicles.signals;
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) else { return false };
    let now = crate::populate::pinned::clock(world);
    let late = s.end_at.is_some_and(|t| now.is_some_and(|c| c >= t - END_LEAD));
    if late { s.red_end.binary_search(&id).is_ok() } else { s.red_start.binary_search(&id).is_ok() }
}
