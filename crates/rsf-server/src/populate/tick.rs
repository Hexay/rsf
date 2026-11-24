//! `SpawnHandler.SpawnTick`: `waitForSeconds(spawn.tick_populations)` (resumed mid-frame), then
//! `SpawnRepeating` per `AllSpawnPopulations` entry, each followed by `waitForEndOfFrame`: the
//! first mid-frame, the second at that frame's end, every later one a frame later. Populations
//! ours does not run keep their frame (`Spawner::slots`). After the walk, the loop's leading
//! `waitForEndOfFrame`, then the next wait.

use bevy_ecs::prelude::*;

use super::{Spawner, drain_despawned, fill, pinned};
use crate::determinism::start::time;
use crate::spawn::SpawnConvars;

#[derive(Debug, Clone, Copy)]
enum At {
    Wait(f32),
    Walk(usize),
    Top,
}

#[derive(Resource, Debug)]
pub struct PopulationTick(At, pub crate::livestock::statics::LivestockStatics);

impl Default for PopulationTick {
    /// The wait starts at boot's end (lockstep's start frame).
    fn default() -> Self {
        Self(At::Wait(SpawnConvars::default().tick_populations), Default::default())
    }
}

/// The coroutine's mid-frame resume: the wait's end runs the first population.
pub fn mid_frame(world: &mut World) {
    let Some(&PopulationTick(At::Wait(until), _)) = world.get_resource::<PopulationTick>() else { return };
    if pinned::active(world) || time(world) < until {
        return;
    }
    world.resource_mut::<PopulationTick>().0 = At::Walk(1);
    step(world, 0);
}

/// The coroutine's end-of-frame resume.
pub fn end_of_frame(world: &mut World) {
    let Some(&PopulationTick(at, _)) = world.get_resource::<PopulationTick>() else { return };
    let slots = world.get_resource::<Spawner>().map_or(0, |s| s.slots.len());
    let next = match at {
        At::Walk(i) if i < slots => {
            step(world, i);
            At::Walk(i + 1)
        }
        At::Walk(_) => At::Top,
        At::Top => At::Wait(time(world) + SpawnConvars::default().tick_populations),
        At::Wait(w) => At::Wait(w),
    };
    world.resource_mut::<PopulationTick>().0 = next;
}

#[crate::probe::hit]
/// port: SpawnHandler.SpawnTick's loop body — `SpawnRepeating` of one `AllSpawnPopulations` slot.
fn step(world: &mut World, slot: usize) {
    drain_despawned(world);
    if let Some(pop) = world.get_resource::<Spawner>().and_then(|s| s.slots.get(slot).copied().flatten()) {
        fill::repeat(world, pop);
    }
}
