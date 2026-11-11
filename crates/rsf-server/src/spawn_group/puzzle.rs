//! A puzzle reset on an `ElectricGenerator`: PostServerLoad's `Invoke(ForcePuzzleReset, 4)`
//! (start list) resets it — its spawn groups cleared and respawned 1 s later, its reset tick
//! restarted at a drawn phase.

use bevy_ecs::prelude::*;

use super::{SpawnGroups, action, spawn};
use crate::entity::invoke_handler::InvokeHandler;
use crate::rand;

/// A puzzle reset's invoke sender: its `GetSpawnGroups`, indices into `SpawnGroups::live`.
#[derive(Component, Debug, Clone)]
pub struct Puzzle(pub Vec<usize>);

/// On the entity carrying a puzzle reset: the reset's sender.
#[derive(Component, Debug, Clone, Copy)]
pub struct PuzzleOf(pub Entity);

#[crate::probe::hit]
/// port: ElectricGenerator.ForcePuzzleReset → PuzzleReset.TryForceReset — DoReset(skipAlerts),
/// then ResetTimer. TODO: the players-within-distance block (none under lockstep), DoReset's IO
/// reset, sleepers cleanup, `danglingSpawnedInstances` and the reset objects' `OnPuzzleReset`
/// (ScientistBoatOilrigManager's boats, RadiationSphere).
pub fn force_reset(world: &mut World, entity: Entity) {
    let Some(PuzzleOf(sender)) = world.get::<PuzzleOf>(entity).copied() else { return };
    let groups = world.get::<Puzzle>(sender).map(|p| p.0.clone()).unwrap_or_default();
    for &g in &groups {
        clear(world, g);
    }
    let r = rand::range(world, "PuzzleReset.ResetTimer", 0.0, 1.0);
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.queue_add(action(sender, "PuzzleReset.RespawnGroups", 1.0, -1.0, 0.0));
        // ResetTimer: CancelInvoke(ResetTick) + InvokeRandomized(ResetTick, r, resetTickTime, 0.5)
        h.queue_add(action(sender, "PuzzleReset.ResetTick", r, 10.0, 0.5));
    }
}

#[crate::probe::hit]
/// port: SpawnGroup.Clear — newest first, each spawn killed and its point freed (Retire).
fn clear(world: &mut World, g: usize) {
    let spawned = std::mem::take(&mut world.resource_mut::<SpawnGroups>().live[g].spawned);
    for &(e, _) in spawned.iter().rev() {
        if world.get_entity(e).is_ok() {
            crate::entity::kill::kill(world, e);
        }
    }
    let mut s = world.resource_mut::<SpawnGroups>();
    s.live[g].free.iter_mut().for_each(|f| *f = true);
}

#[crate::probe::hit]
/// port: PuzzleReset.RespawnGroups — `Spawn()` on each group.
pub fn respawn_groups(world: &mut World, sender: Entity) {
    let groups = world.get::<Puzzle>(sender).map(|p| p.0.clone()).unwrap_or_default();
    for g in groups {
        spawn::spawn_tick(world, g);
    }
}
