//! `BoatAI`'s sync vars (auto-saved on the BoatAI entity, weaver ids 0..2: `GroupId` int,
//! `BoatID` NetworkableId, `LoadModeSync` int) and its `PostServerLoad` by `LoadMode`.

use std::ops::Range;

use bevy_ecs::prelude::*;

use crate::entity::{NetId, NetIndex, Networkable, sync_vars};
use crate::probe::V;

/// `BoatAI.AILoadMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum LoadMode {
    LoadAi = 0,
    KillAi = 1,
    KillBoat = 2,
}

const VARS: [Range<usize>; 3] = [0..4, 4..12, 12..16];
const GROUP: u8 = 0;
const BOAT: u8 = 1;
const MODE: u8 = 2;

/// A saved BoatAI's `(BoatID, LoadModeSync)` from its record's sync vars.
pub fn saved_boat_mode(sync: &[u8]) -> Option<(u64, i32)> {
    let boat = sync.get(VARS[BOAT as usize].clone())?;
    let mode = sync.get(VARS[MODE as usize].clone())?;
    Some((u64::from_le_bytes(boat.try_into().ok()?), i32::from_le_bytes(mode.try_into().ok()?)))
}

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 16).then(|| VARS.to_vec())
}

fn is_ai(world: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(world, e, "BoatAI")
}

fn var(world: &World, ai: Entity, id: u8) -> Option<&[u8]> {
    sync_vars::bytes(world, ai)?.get(VARS[id as usize].clone())
}

fn write(world: &mut World, ai: Entity, id: u8, v: &[u8]) -> bool {
    let Some(mut rec) = world.get_mut::<crate::entity::saved::Restored>(ai) else { return false };
    let Some(base) = rec.0.base_entity.as_deref_mut() else { return false };
    let b = base.sync_vars.get_or_insert_with(|| vec![0; 16]);
    b.resize(b.len().max(16), 0);
    b[VARS[id as usize].clone()].copy_from_slice(v);
    true
}

/// The weaver setter: unequal (`IsSyncVarEqual`) → the value and `QueueSyncVar`.
fn set(world: &mut World, ai: Entity, id: u8, v: &[u8]) {
    if var(world, ai, id) != Some(v) && write(world, ai, id, v) {
        sync_vars::queue(world, ai, id, layout);
    }
}

/// A fresh BoatAI's vars are 0 (its children.json template carries the dumped boat's).
pub fn reset(world: &mut World, ai: Entity) {
    for id in [GROUP, BOAT, MODE] {
        let zero = vec![0; VARS[id as usize].len()];
        write(world, ai, id, &zero);
    }
}

/// `OnGroupChanged`: `GroupId = groupId`.
pub fn set_group(world: &mut World, ai: Entity, group: i32) {
    set(world, ai, GROUP, &group.to_le_bytes());
}

/// SetupInternal's `BoatID = _boat.net.ID`.
pub fn set_boat(world: &mut World, ai: Entity, boat: Entity) {
    let id = world.get::<Networkable>(boat).map_or(0, |n| n.id.0);
    set(world, ai, BOAT, &id.to_le_bytes());
}

pub fn set_load_mode(world: &mut World, ai: Entity, mode: LoadMode) {
    set(world, ai, MODE, &(mode as i32).to_le_bytes());
}

fn int(world: &World, ai: Entity, id: u8) -> i64 {
    var(world, ai, id).map_or(0, |b| match b.len() {
        8 => u64::from_le_bytes(b.try_into().unwrap_or_default()) as i64,
        _ => i64::from(i32::from_le_bytes(b.try_into().unwrap_or_default())),
    })
}

/// Every loaded BoatAI's [`boat_post_server_load`], in net id order. Not in a replayed window (a
/// live snapshot: vanilla never ran PostServerLoad there).
pub fn post_server_load(world: &mut World) {
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        return;
    }
    let mut es: Vec<(u64, Entity)> = world.query::<(Entity, &Networkable)>().iter(world).filter(|(e, _)| is_ai(world, *e)).map(|(e, n)| (n.id.0, e)).collect();
    es.sort_unstable();
    for (_, e) in es {
        boat_post_server_load(world, e);
    }
}

/// port: BoatAI.PostServerLoad — the boat `BoatID` names: `LoadAi` sets the AI up again,
/// `KillAi` kills it, `KillBoat` kills the boat (`AdminKillNoLoot(killMountedNPCs: false)`) and
/// it. `KillAllRemainingScientists(skipLoot)` kills none: `_hasSpawnedScientists` is not saved.
#[crate::probe::hit]
pub fn boat_post_server_load(world: &mut World, ai: Entity) {
    let id = NetId(int(world, ai, BOAT) as u64);
    let Some(boat) = world.resource::<NetIndex>().0.get(&id).copied() else { return };
    if !crate::deployable::ctx::is(world, boat, "BaseBoat") {
        return;
    }
    match int(world, ai, MODE) {
        0 => super::super::boat::setup_ai(world, boat),
        1 => crate::entity::kill::kill(world, ai),
        2 => {
            crate::children::link_restored_under(world, boat);
            if crate::deployable::ctx::is(world, boat, "RHIB") {
                crate::vehicle::loot::admin_kill_no_loot(world, boat, false);
            } else {
                crate::entity::kill::kill(world, boat);
            }
            if world.get_entity(ai).is_ok() {
                crate::entity::kill::kill(world, ai);
            }
        }
        _ => {}
    }
}

macro_rules! var_field {
    ($path:literal, $id:expr) => {
        crate::probe::inventory::submit! {
            crate::watch::Field {
                path: $path,
                read: |w, e| is_ai(w, e).then(|| V::Int(int(w, e, $id))),
                set: Some(|w, e, v| {
                    let x = v.as_i64().ok_or_else(|| format!("not an int: {v}"))?;
                    let ok = if $id == BOAT { write(w, e, $id, &(x as u64).to_le_bytes()) } else { write(w, e, $id, &(x as i32).to_le_bytes()) };
                    ok.then_some(()).ok_or_else(|| "no record".to_owned())
                }),
            }
        }
    };
}

var_field!("__sync_GroupId", GROUP);
var_field!("__sync_BoatID", BOAT);
var_field!("__sync_LoadModeSync", MODE);
