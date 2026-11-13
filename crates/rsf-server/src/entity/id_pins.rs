//! Replay-only net id pins (docs/net/REPLAY.md § How it works (uid sequence)): where ours can't
//! reproduce vanilla's `TakeUID` sequence, the recorded ids put ours' counter back on it.
//! - `spawn_ids`: each `entity.spawn` line's id from vanilla's reply; ours' spawn of the same
//!   line takes it, whatever ours allocated before.
//! - Pins of entities ours never spawns at runtime (metal detector sources, grazed grass of
//!   unrecorded herds, populations it doesn't run) keep their uid reserved, so ours' takes pass
//!   over it as vanilla's did; so do scene groups' unseen loot containers on a world without
//!   group data (`reserve_unseen_group_loot`).

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::entity::{NetId, NetIds};
use crate::gather::pins::{SpawnPins, WorldPin};
use crate::truth::Prefabs;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct IdPins {
    /// `[entity.spawn arguments, vanilla's id]`, in command order.
    #[serde(default)]
    spawn_ids: Vec<(String, u64)>,
}

/// Spawned only by systems ours doesn't run; `DepletedArea` (grazed grass) unless the herds'
/// decisions are recorded (`livestock::overgrazed` spawns them then).
const UNMADE: [&str; 2] = ["MetalDetectorSource", "DepletedArea"];

/// Before `entity.spawn <args>` takes its id: the id vanilla's reply named for the same line.
pub fn before_spawn(world: &mut World, args: &str) {
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return };
    let ids = &mut pins.stream.ids.spawn_ids;
    let Some(i) = ids.iter().position(|(a, _)| a.trim() == args.trim()) else { return };
    let (_, id) = ids.remove(i);
    world.resource_mut::<NetIds>().take_next_as(id);
}

/// An id `ServerInit` takes for a loaded entity: in a replayed window vanilla took it at its own
/// boot, long before (`NetIds::aside`).
pub fn take_for_loaded(world: &mut World) -> u64 {
    if world.get_resource::<SpawnPins>().is_some_and(|p| p.uid_base.is_some()) {
        NetIds::aside(world, |w| w.resource_mut::<NetIds>().take().0)
    } else {
        world.resource_mut::<NetIds>().take().0
    }
}

/// Startup: reserves the uids of the pins `placeable` places and of the fresh ones ours never
/// spawns itself (`UNMADE` types, prefabs of populations it skips).
pub fn reserve(world: &mut World, pins: &[WorldPin], placeable: impl Fn(&World, &WorldPin) -> bool, skipped: &[u32]) {
    let herds = world.get_resource_mut::<SpawnPins>().is_some_and(|mut p| p.clocks.herd_recorded());
    let prefabs = world.resource::<Prefabs>();
    let unmade_type = |t: &str| !(herds && t == "DepletedArea");
    let unmade = |p: &WorldPin| {
        p.at.is_some()
            && (skipped.contains(&p.prefab)
                || prefabs.get(p.prefab).is_some_and(|i| UNMADE.iter().any(|t| unmade_type(t) && i.is(t))))
    };
    let reserved: Vec<u64> = pins.iter().filter(|p| placeable(world, p) || unmade(p)).map(|p| p.uid).collect();
    let mut ids = world.resource_mut::<NetIds>();
    reserved.into_iter().for_each(|u| ids.reserve(NetId(u)));
}

/// After `spawn_group::load`, when this world has no scene groups: each loot container vanilla
/// spawned in the window and never showed (a `loot` record past `uid_base`, no pin) was a group's
/// (unsaved, so in no save either); its ids — entity, inventory, items through the last one its
/// spawn's `SpawnLoot` made — stay reserved.
pub fn reserve_unseen_group_loot(world: &mut World) {
    if world.contains_resource::<crate::spawn_group::SpawnGroups>() {
        return;
    }
    let Some(pins) = world.get_resource::<SpawnPins>() else { return };
    let Some(base) = pins.uid_base else { return };
    let ranges: Vec<_> = pins
        .clocks
        .loot
        .iter()
        .filter_map(|(k, ticks)| {
            let ent: u64 = k.parse().ok().filter(|&e| e > base && !pins.world.iter().any(|p| p.uid == e))?;
            let last = ticks.front()?.pairs.iter().map(|p| p[0]).max().unwrap_or(0).max(ent + 1);
            Some(ent..=last)
        })
        .collect();
    let mut ids = world.resource_mut::<NetIds>();
    ranges.into_iter().flatten().for_each(|u| ids.reserve(NetId(u)));
}
