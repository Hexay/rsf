//! A replay's plant pins (`rsf.pins` `plant_ticks`, tools/replay plant_ticks.rs): the phase of
//! a restored plant's `RunUpdate` invoke, which the save does not carry. Each run is the first
//! recorded snapshot whose `totalAge` passed ours; ours runs then, a little ahead of the
//! snapshot (its frame's queued update). Runs past the recording keep ours' own grid.
//! Docs: docs/server/FARMING.md § Pins.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::{Farming, Growable};
use crate::deployable::{Timer as DeployTimer, farm::Timer};
use crate::entity::invoke::{Invoke, schedule};

/// A run precedes the snapshot that shows it by up to one 125 ms update batch.
const AHEAD: f64 = 0.0625;

#[derive(Deserialize, Debug, Clone, Default)]
pub struct PlantPins {
    /// Plant uid (string keys) → `[t, totalAge]`, pins' clock seconds.
    #[serde(default)]
    plant_ticks: HashMap<String, Vec<[f64; 2]>>,
}

/// Seconds from now to the recorded run that moves `id`'s age past `age`; `None` unpinned or
/// none ahead.
fn next_recorded(world: &World, id: u64, age: f32) -> Option<f32> {
    let clock = crate::populate::pinned::clock(world)?;
    crate::entity::id_pins::vanilla_rows(world, id).then_some(())?;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    let ticks = pins.plants.plant_ticks.get(&id.to_string())?;
    let t = ticks.iter().find(|t| t[1] > f64::from(age))?[0] - AHEAD;
    Some((t - clock).max(0.0) as f32)
}

/// After a run: the delay to the next recorded run, else `own` (planttick + jitter).
pub fn next_delay(world: &World, id: u64, own: f32) -> f32 {
    let age = world.resource::<Farming>().0.growables.get(&id).map_or(f32::MAX, |g| g.age);
    next_recorded(world, id, age).unwrap_or(own)
}

/// When the pins' clock starts (`populate::pinned`): each restored plant's next run moves onto
/// the recording.
pub fn phase_restored(world: &mut World) {
    let Some(f) = world.get_resource::<Farming>() else { return };
    let ids: Vec<u64> = f.0.growables.keys().copied().collect();
    for id in ids {
        let Some(e) = super::entity_of(world, id).filter(|&e| world.get::<Growable>(e).is_some() && world.get::<crate::entity::saved::Restored>(e).is_some()) else { continue };
        let age = world.resource::<Farming>().0.growables.get(&id).map_or(f32::MAX, |g| g.age);
        if let Some(delay) = next_recorded(world, id, age) {
            schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::RunUpdate)), delay);
        }
    }
}
