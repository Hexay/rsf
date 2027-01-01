//! Replay-only net id pins (docs/net/replay/HOW-IT-WORKS.md § How it works (uid sequence)): where ours can't
//! reproduce vanilla's `TakeUID` sequence, the recorded ids put ours' counter back on it.
//! - `spawn_ids`: each `entity.spawn` line's id from vanilla's reply; ours' spawn of the same
//!   line takes it, whatever ours allocated before (reserved from the start: `reserve_spawns`).
//! - `subfill_ids`: a fill's k-th spawn in SubFill call c takes the k-th uid vanilla's call c
//!   spawned (`populate::fill`), even one reserved for its pin.
//! - `taken_ids`, `unseen_npcs`: runs of ids vanilla gave unseen spawns ours doesn't make stay reserved.
//! - DoPlace, a cast's bobber: the entity takes the uid of vanilla's at the same spot (`before_place`).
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
    /// Per recorded `DensitySpawnPopulation.SubFill` call, the uids of its spawns in uid order.
    #[serde(default)]
    subfill_ids: Vec<std::collections::VecDeque<u64>>,
    /// `(first uid, count)` runs vanilla gave spawns ours doesn't make (tools/replay unseen_ids.rs).
    #[serde(default)]
    taken_ids: Vec<(u64, u64)>,
    /// `(uid, prefab)` of NPCs ours doesn't make and of their jungle kits' tools: the loadouts say how many ids each took.
    #[serde(default)]
    unseen_npcs: Vec<(u64, u32)>,
    /// Each id vanilla's stream snapshotted and its prefab ([`pinned_entity`]).
    #[serde(default, deserialize_with = "uid_keys")]
    net_prefabs: std::collections::HashMap<u64, u32>,
    /// Fresh world pins a DoPlace of ours already took (`before_place`).
    #[serde(skip)]
    placed: Vec<u64>,
    /// `spawn_ids`' ids reserved for their lines (`reserve_spawns`).
    #[serde(skip)]
    held: std::collections::HashSet<u64>,
}

/// Gotcha: under `#[serde(flatten)]` (`StreamPins::ids`) serde_json hands map keys over as strings only.
fn uid_keys<'de, D: serde::Deserializer<'de>>(d: D) -> Result<std::collections::HashMap<u64, u32>, D::Error> {
    let m = std::collections::HashMap::<String, u32>::deserialize(d)?;
    m.into_iter().map(|(k, v)| k.parse().map(|k| (k, v)).map_err(serde::de::Error::custom)).collect()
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
    let mut ids = world.resource_mut::<NetIds>();
    // reserved when the pin would be placed too (a barricade's snapshot): it then finds its uid taken
    ids.unreserve(NetId(uid));
    ids.take_next_as(uid);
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
    let held = pins.stream.ids.held.remove(&id);
    let mut ids = world.resource_mut::<NetIds>();
    if held {
        ids.unreserve(NetId(id));
    }
    ids.take_next_as(id);
}

/// Startup: `spawn_ids`' ids wait for their lines: ours' counter ahead of vanilla's would give them
/// away, and the pins keyed by them would find no entity (hunt-3 s13's lamb).
pub fn reserve_spawns(world: &mut World) {
    world.resource_scope(|world, mut pins: Mut<SpawnPins>| {
        use crate::spawn_group::{jungle::kit_ids, loadout::spawn_ids};
        let run = |&(uid, prefab): &(u64, u32)| {
            let npc = spawn_ids(world, prefab).map(|n| (uid, n));
            let run = npc.or_else(|| kit_ids(world, prefab).map(|n| (uid - 1, n)));
            if run.is_none() {
                tracing::warn!("pins: unseen npc {uid} of prefab {prefab}: no loadout says how many ids it took");
            }
            run
        };
        let npcs: Vec<(u64, u64)> = pins.stream.ids.unseen_npcs.iter().filter_map(run).collect();
        pins.stream.ids.taken_ids.extend(npcs);
        let mut ids = world.resource_mut::<NetIds>();
        let by_line = &mut pins.stream.ids;
        by_line.taken_ids.iter().flat_map(|&(first, n)| first..first + n).for_each(|u| ids.reserve(NetId(u)));
        for &(_, id) in &by_line.spawn_ids {
            if ids.free(NetId(id)) {
                ids.reserve(NetId(id));
                by_line.held.insert(id);
            }
        }
    });
}

/// Ours' entity for a pin keyed by vanilla's net id: none when ours' entity under that id is of
/// another prefab than vanilla's snapshots named (an id shift gave the id away: combat4-climate-s38's
/// calf 45201 pins once posed a bandage). An id vanilla never snapshotted passes unchecked.
pub fn pinned_entity(world: &World, vanilla_id: u64) -> Option<Entity> {
    let e = world.get_resource::<crate::entity::NetIndex>()?.0.get(&NetId(vanilla_id)).copied()?;
    let want = world.get_resource::<SpawnPins>().and_then(|p| p.stream.ids.net_prefabs.get(&vanilla_id).copied());
    let ours = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    want.is_none_or(|w| ours == Some(w)).then_some(e)
}

/// Whether pin rows keyed by `id` (vanilla's) may apply to ours' entity under `id`: false only when
/// that entity is of another prefab ([`pinned_entity`]); no entity of ours there yet passes.
pub fn vanilla_rows(world: &World, id: u64) -> bool {
    world.get_resource::<crate::entity::NetIndex>().is_none_or(|ix| !ix.0.contains_key(&NetId(id))) || pinned_entity(world, id).is_some()
}

/// The uid of the next spawn vanilla's open SubFill call (`rand`'s index of `call`) made, taken
/// off its queue.
pub fn subfill_uid(world: &mut World, call: usize) -> Option<NetId> {
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    pins.stream.ids.subfill_ids.get_mut(call)?.pop_front().map(NetId)
}

/// Whether the recording lists its SubFill calls' spawns (`subfill_ids`).
pub fn subfill_recorded(world: &World) -> bool {
    world.get_resource::<SpawnPins>().is_some_and(|p| !p.stream.ids.subfill_ids.is_empty())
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
