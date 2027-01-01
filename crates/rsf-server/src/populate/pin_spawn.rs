//! Placing a recording's world pins (`pinned`): as their population's, or as the loot / item
//! pickups / simulated types no population has, with their recorded uids.

use bevy_ecs::prelude::*;

use super::{Env, Spawner, place};
use crate::entity::{NetId, NetIds, NetIndex, Transform};
use crate::gather::pins::WorldPin;
use crate::physics::Physics;

/// Spawns pins whose prefab a run population has, as one of it (later ones with their children);
/// returns how many.
pub(super) fn spawn(world: &mut World, pins: &[WorldPin], children: bool) -> usize {
    if pins.is_empty() {
        return 0;
    }
    let Some(mut s) = world.remove_resource::<Spawner>() else {
        return 0;
    };
    let phys = world.resource::<Physics>().clone();
    let w = Env {
        phys: &phys,
        layers: &s.layers,
        live: None,
    };
    let mut placed = 0;
    for p in pins {
        let taken = world.resource::<NetIndex>().0.contains_key(&NetId(p.uid));
        if taken {
            dropped(world, p, "uid taken");
            continue;
        }
        if p.group_spawn {
            if crate::spawn_group::pinned::spawn(world, p.prefab, p.uid) {
                placed += 1;
            } else {
                dropped(world, p, "no spawn group with room");
            }
            continue;
        }
        let Some((pop, pickup)) = placeable(world, &s, p) else {
            if super::pin_live::is_root(world, p) {
                if super::pin_live::place_root(world, p) {
                    super::pin_live::place_children(world, p);
                    if p.at.is_some() {
                        crate::spawn_group::pinned::object_spawned(world, p.uid, p.prefab, p.pose().0);
                    }
                    placed += 1;
                } else {
                    dropped(world, p, "snapshot undecodable");
                }
            } else if p.at.is_some() && crate::spawn_group::pinned::posed(world, p.prefab) {
                let (pos, rot) = p.pose();
                if crate::spawn_group::pinned::spawn_at(world, p.prefab, p.uid, pos, rot) {
                    placed += 1;
                } else {
                    dropped(world, p, "posed spawn not created");
                }
            } else {
                dropped(world, p, "no population, spawn group or live root places it");
            }
            continue;
        };
        let (position, rotation) = crate::animal::shadow::spawn_pose(world, p);
        let tf = Transform { position, rotation };
        let pops = &s.handler.populations;
        // A recorded population also covers a LIVE prefab's pin, which `placeable` gives none (IsPopulationSpawn).
        let pop = pop.or_else(|| p.population.and_then(|id| s.handler.by_filename_id(id)));
        // a LIVE prefab's population is skipped for placing, not for its Spawnable.Population
        let listing = || pops.iter().find(|q| q.prefabs.iter().any(|e| e.id == p.prefab)).map(|q| q.def.filename_string_id);
        let id = p.population.or_else(|| pop.map(|i| pops[i].def.filename_string_id)).or_else(listing).unwrap_or(0);
        // A container's contents take the ids after its own, at boot and in the window alike.
        world.resource_mut::<NetIds>().rebase(p.uid);
        let ok = crate::entity::associated::from_save(world, p.unsaved, |wd| place(wd, Some(NetId(p.uid)), p.prefab, tf, id, &w, children, false)).is_some();
        world.resource_mut::<NetIds>().restore();
        if ok {
            if p.unsaved || (pop.is_none() && (pickup || spawn_group_loot(world, p.prefab))) {
                unsave(world, p.uid);
                if let Some(e) = world.resource::<NetIndex>().0.get(&NetId(p.uid)).copied() {
                    crate::loot::refresh::take_recorded_countdown(world, e);
                    crate::loot::unsaved_held::attach(world, e, &p.held);
                }
            }
            if let Some(i) = pop {
                s.handler.add_instance(i, p.prefab, position);
            }
            super::pin_live::place_children(world, p);
            if let Some(e) = world.resource::<NetIndex>().0.get(&NetId(p.uid)).copied().filter(|_| p.at.is_some()) {
                crate::spawn_group::junk_misplaced::kill_misplaced(world, e);
            }
            placed += 1;
        } else {
            dropped(world, p, "place failed");
        }
    }
    world.insert_resource(s);
    placed
}

/// A pin this doesn't place, by prefab and reason: grep `pins: dropped` for a run's census.
fn dropped(world: &World, p: &WorldPin, why: &str) {
    let name = world.resource::<crate::truth::StringPool>().name(p.prefab).rsplit('/').next().unwrap_or_default().to_owned();
    tracing::warn!("pins: dropped {} {name} at {:?}: {why}", p.uid, p.at);
}

/// Whether [`spawn`] places pin `p` (its uid is reserved for it).
pub(super) fn places(world: &World, s: &Spawner, p: &WorldPin) -> bool {
    p.group_spawn || placeable(world, s, p).is_some() || super::pin_live::is_root(world, p) || (p.at.is_some() && crate::spawn_group::pinned::posed(world, p.prefab))
}

/// Whether this places pin `p`: as its population's (index), else as loot / an item pickup
/// (`true`: a pickup) no population has.
pub(super) fn placeable(world: &World, s: &Spawner, p: &WorldPin) -> Option<(Option<usize>, bool)> {
    let pop = s
        .handler
        .populations
        .iter()
        .position(|q| q.prefabs.iter().any(|e| e.id == p.prefab))
        .filter(|_| !s.skipped_prefabs.contains(&p.prefab));
    // an in-window LockedByEntCrate is a wreck's (heli or Bradley OnDied)
    if p.at.is_some() && world.resource::<crate::truth::Prefabs>().get(p.prefab).is_some_and(|i| i.is("LockedByEntCrate")) {
        return None;
    }
    // A junkpile's spawn groups place simulated types no population has (crates, vehicle parts);
    // a monument's, item pickups (keycards).
    let pickup = world.resource::<crate::truth::Prefabs>().get(p.prefab).is_some_and(|i| i.fields.item_pickup.is_some());
    let other = pickup || super::simulated(world, p.prefab) || crate::animal::is_animal(world, p.prefab);
    (pop.is_some() || other).then_some((pop, pickup))
}

/// Loot no population has: a SpawnGroup's (radtown, junkpile, roadside), never a hackable crate
/// (events spawn those, saved).
fn spawn_group_loot(world: &World, prefab: u32) -> bool {
    let prefabs = world.resource::<crate::truth::Prefabs>();
    prefabs.get(prefab).is_some_and(|i| i.is("LootContainer") && !i.is("HackableLockedCrate"))
}

/// port: SpawnGroup.Spawn(int) — its `enableSaving = false` (BlockSpawnedEntitySaving) on a pinned spawn;
/// set before `Spawn` in vanilla, so its loot's held entities never save either.
#[crate::probe::hit]
fn unsave(world: &mut World, uid: u64) {
    let Some(e) = world.resource::<NetIndex>().0.get(&NetId(uid)).copied() else { return };
    crate::persist::save_list::disable_saving(world, e);
    if let Some(items) = world.get::<crate::loot::LootInventory>(e).map(|l| l.0.items.clone()) {
        crate::persist::held_saving::forbid(world, &items);
    }
}
