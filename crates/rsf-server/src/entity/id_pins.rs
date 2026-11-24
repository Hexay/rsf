//! Replay-only net id pins (docs/net/replay/HOW-IT-WORKS.md § How it works (uid sequence)): where ours can't
//! reproduce vanilla's `TakeUID` sequence, the recorded ids put ours' counter back on it.
//! - `spawn_ids`: each `entity.spawn` line's id from vanilla's reply; ours' spawn of the same
//!   line takes it, whatever ours allocated before.
//! - `population_ids`: a fill's k-th spawn of a population takes vanilla's k-th in-window uid of it
//!   (`populate::fill`), even one reserved for its pin.
//! - DoPlace: a placed entity takes the uid of vanilla's at the same spot (`before_place`).
//! - Pins of entities ours never spawns at runtime (metal detector sources, grazed grass of
//!   unrecorded herds, populations it doesn't run) keep their uid reserved, so ours' takes pass
//!   over it as vanilla's did.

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
    /// The in-window population spawns' uids by `Spawnable.Population` (filename id, a string
    /// key under `flatten`), in uid order.
    #[serde(default)]
    population_ids: std::collections::BTreeMap<String, std::collections::VecDeque<u64>>,
    /// Fresh world pins a DoPlace of ours already took (`before_place`).
    #[serde(skip)]
    placed: Vec<u64>,
}

/// How far ours' placement may land from vanilla's and still be the same DoPlace.
const PLACE_MATCH: f32 = 0.5;

/// Before a DoPlace spawns `prefab` at `pos`: the uid of the nearest fresh world pin of the same
/// prefab there (vanilla's entity of the same placement), whatever ours allocated before.
pub fn before_place(world: &mut World, prefab: u32, pos: [f32; 3]) {
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return };
    let pins = &mut *pins;
    let taken = &pins.stream.ids.placed;
    let d2 = |p: &WorldPin| p.pos.iter().zip(pos).map(|(a, b)| (a - b) * (a - b)).sum::<f32>();
    let Some(uid) = pins
        .world
        .iter()
        .filter(|p| p.at.is_some() && p.prefab == prefab && !taken.contains(&p.uid) && d2(p) <= PLACE_MATCH * PLACE_MATCH)
        .min_by(|a, b| d2(a).total_cmp(&d2(b)).then(a.uid.cmp(&b.uid)))
        .map(|p| p.uid)
    else {
        return;
    };
    pins.stream.ids.placed.push(uid);
    world.resource_mut::<NetIds>().take_next_as(uid);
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

/// The uid of vanilla's next in-window spawn of `population` (a fill's), taken off the queue.
pub fn population_uid(world: &mut World, population: u32) -> Option<NetId> {
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    pins.stream.ids.population_ids.get_mut(&population.to_string())?.pop_front().map(NetId)
}

/// Whether the recording lists its in-window population spawns (`population_ids`).
pub fn population_recorded(world: &World) -> bool {
    world.get_resource::<SpawnPins>().is_some_and(|p| !p.stream.ids.population_ids.is_empty())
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
