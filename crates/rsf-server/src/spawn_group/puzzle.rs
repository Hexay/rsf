//! A puzzle reset on an `ElectricGenerator`: PostServerLoad's `Invoke(ForcePuzzleReset, 4)`
//! (start list) resets it — its spawn groups cleared and respawned 1 s later, its reset objects
//! told (`OnPuzzleReset`), its reset tick restarted at a drawn phase.

use bevy_ecs::prelude::*;

use super::{SpawnGroups, action, boat, spawn};
use crate::entity::invoke_handler::InvokeHandler;
use crate::rand;

/// A puzzle reset's invoke sender: its `GetSpawnGroups`, indices into `SpawnGroups::live`.
#[derive(Component, Debug, Clone)]
pub struct Puzzle(pub Vec<usize>);

/// On the entity carrying a puzzle reset: the reset's sender.
#[derive(Component, Debug, Clone, Copy)]
pub struct PuzzleOf(pub Entity);

/// The `GetResetObjects` with an `OnPuzzleReset` ours ports, on the reset's sender.
#[derive(Component, Debug, Clone, Default)]
pub struct ResetObjects(pub Vec<ResetObject>);

#[derive(Debug, Clone)]
pub enum ResetObject {
    Boats(boat::Manager),
    Radiation(Entity),
}

/// The reset objects at `places` (`$resetObjects`): a boat spawner by its place, a radiation
/// sphere by its position. The rest (landing trigger, notification, achievements) have no
/// server state ours keeps.
pub fn reset_objects(world: &mut World, places: &[String]) -> ResetObjects {
    let mut out = Vec::new();
    for p in places {
        let spawner = world.resource::<SpawnGroups>().boats.iter().position(|b| &b.place == p);
        if let Some(spawner) = spawner {
            out.push(ResetObject::Boats(boat::Manager { spawner, boats: Vec::new() }));
            continue;
        }
        let sphere = position_of(p).and_then(|at| super::entity_at(world, at)).map(|(e, ..)| e);
        if let Some(e) = sphere.filter(|&e| world.get::<crate::radiation_sphere::RadiationSphere>(e).is_some()) {
            out.push(ResetObject::Radiation(e));
        }
    }
    ResetObjects(out)
}

/// A tools/tap place's position: `/path@x,y,z` as float bits.
fn position_of(place: &str) -> Option<crate::math::Vec3> {
    let mut bits = place.rsplit_once('@')?.1.split(',').map(|h| u32::from_str_radix(h, 16).ok().map(f32::from_bits));
    Some(crate::math::Vec3::new(bits.next()??, bits.next()??, bits.next()??))
}

#[crate::probe::hit]
/// port: ElectricGenerator.ForcePuzzleReset → PuzzleReset.TryForceReset — DoReset(skipAlerts),
/// then ResetTimer. TODO: the players-within-distance block (none under lockstep), DoReset's IO
/// reset and sleepers cleanup.
pub fn force_reset(world: &mut World, entity: Entity) {
    let Some(PuzzleOf(sender)) = world.get::<PuzzleOf>(entity).copied() else { return };
    kill_dangling(world, entity);
    let groups = world.get::<Puzzle>(sender).map(|p| p.0.clone()).unwrap_or_default();
    for &g in &groups {
        clear(world, g);
    }
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.queue_add(action(sender, "PuzzleReset.RespawnGroups", 1.0, -1.0, 0.0));
    }
    on_puzzle_reset(world, sender);
    let r = rand::range(world, "PuzzleReset.ResetTimer", 0.0, 1.0);
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        // ResetTimer: CancelInvoke(ResetTick) + InvokeRandomized(ResetTick, r, resetTickTime, 0.5)
        h.queue_add(action(sender, "PuzzleReset.ResetTick", r, 10.0, 0.5));
    }
}

/// The loaded `puzzleReset.danglingSpawnedInstances` of a generator, taken once.
#[derive(Component, Debug, Clone)]
pub struct Dangling(pub Vec<u64>);

#[crate::probe::hit]
/// port: PuzzleReset.DoReset's `danglingSpawnedInstances` — the save's spawn-group entities
/// (Load), each still valid killed, the list then freed.
fn kill_dangling(world: &mut World, generator: Entity) {
    // a window's live save: vanilla's boot reset ran long before, the list is the save's own
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        return;
    }
    let ids = match world.entity_mut(generator).take::<Dangling>() {
        Some(Dangling(ids)) => ids,
        None => world
            .get::<crate::persist::disk::DiskOnly>(generator)
            .and_then(|r| r.0.puzzle_reset.as_ref())
            .map(|p| p.dangling_spawned_instances.iter().map(|i| i.0).collect())
            .unwrap_or_default(),
    };
    world.entity_mut(generator).insert(Dangling(Vec::new()));
    for id in ids {
        let e = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied();
        if let Some(e) = e.filter(|&e| world.get_entity(e).is_ok()) {
            // TODO: generally in kill; there it also took held entities vanilla keeps (social2-poi-s38)
            crate::loot::on_destroy(world, e);
            crate::entity::kill::kill(world, e);
        }
    }
}

#[crate::probe::hit]
/// port: PuzzleReset.DoReset's `SendMessage("OnPuzzleReset")` to each reset object.
fn on_puzzle_reset(world: &mut World, sender: Entity) {
    let Some(mut objects) = world.entity_mut(sender).take::<ResetObjects>() else { return };
    for o in &mut objects.0 {
        match o {
            ResetObject::Boats(m) => boat::on_puzzle_reset(world, m),
            ResetObject::Radiation(e) => crate::radiation_sphere::on_puzzle_reset(world, *e),
        }
    }
    world.entity_mut(sender).insert(objects);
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
