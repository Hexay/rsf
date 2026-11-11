//! `PlayerMetabolism.Save` / `SaveDelta` / `GetChangedMask` / `SendChanges` (RPC
//! `UpdateMetabolism` to the owner; no spectators).

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::PlayerMetabolism as ProtoMetabolism;

use super::Metabolism;
use crate::entity::player::Player;
use crate::entity::{Networkable, rpc};
use crate::net::Outbox;
use crate::truth::StringPool;

fn health(world: &World, e: Entity) -> f32 {
    world.get::<Player>(e).map_or(0.0, |p| p.health)
}

/// port: PlayerMetabolism.Save
#[crate::probe::hit]
pub fn save_of(m: &Metabolism, health: f32) -> ProtoMetabolism {
    ProtoMetabolism {
        calories: m.calories.value,
        hydration: m.hydration.value,
        heartrate: m.heartrate.value,
        temperature: m.temperature.value,
        radiation_level: m.radiation_level.value,
        radiation_poisoning: m.radiation_poison.value,
        wetness: m.wetness.value,
        dirtyness: m.dirtyness.value,
        oxygen: m.oxygen.value,
        bleeding: m.bleeding.value,
        comfort: m.comfort.value,
        poison: m.poison.value,
        pending_health: m.pending_health.value,
        health,
        changed_mask: 0,
    }
}

/// port: PlayerMetabolism.Save of a player (a fresh one's start values when it has none).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity) -> ProtoMetabolism {
    let m = world.get::<Metabolism>(e).cloned().unwrap_or_default();
    save_of(&m, health(world, e))
}

/// port: PlayerMetabolism.GetChangedMask — calories, hydration, temperature, wetness and comfort
/// by tenths of their range, the rest by 0.01, health by more than 0.01 since the last send.
#[crate::probe::hit]
fn changed_mask(m: &mut Metabolism, health: f32) -> u32 {
    let checks: [(u32, bool); 12] = [
        (0x1, m.calories.has_greatly_changed()),
        (0x2, m.hydration.has_greatly_changed()),
        (0x4, m.heartrate.has_changed()),
        (0x8, m.temperature.has_greatly_changed()),
        (0x10, m.radiation_level.has_changed()),
        (0x20, m.radiation_poison.has_changed()),
        (0x40, m.wetness.has_greatly_changed()),
        (0x80, m.oxygen.has_changed()),
        (0x100, m.bleeding.has_changed()),
        (0x200, m.comfort.has_greatly_changed()),
        (0x400, m.poison.has_changed()),
        (0x800, m.pending_health.has_changed()),
    ];
    let mut mask = checks.iter().filter(|c| c.1).fold(0, |acc, c| acc | c.0);
    if (health - m.sent_health).abs() > 0.01 {
        mask |= 0x1000;
        m.sent_health = health;
    }
    mask
}

/// port: PlayerMetabolism.SaveDelta
#[crate::probe::hit]
fn save_delta(m: &Metabolism, health: f32, mask: u32) -> ProtoMetabolism {
    let full = save_of(m, health);
    let pick = |bit: u32, v: f32| if mask & bit != 0 { v } else { 0.0 };
    ProtoMetabolism {
        changed_mask: mask,
        calories: pick(0x1, full.calories),
        hydration: pick(0x2, full.hydration),
        heartrate: pick(0x4, full.heartrate),
        temperature: pick(0x8, full.temperature),
        radiation_level: pick(0x10, full.radiation_level),
        radiation_poisoning: pick(0x20, full.radiation_poisoning),
        wetness: pick(0x40, full.wetness),
        oxygen: pick(0x80, full.oxygen),
        bleeding: pick(0x100, full.bleeding),
        comfort: pick(0x200, full.comfort),
        poison: pick(0x400, full.poison),
        pending_health: pick(0x800, full.pending_health),
        health: pick(0x1000, full.health),
        dirtyness: 0.0,
    }
}

/// port: PlayerMetabolism.SendChanges — the changed mask always advances; a full `Save` when
/// dirty or a full snapshot is due, else the delta, nothing when neither.
#[crate::probe::hit]
pub fn send_changes(world: &mut World, e: Entity) {
    let health = health(world, e);
    let Some(mut m) = world.get_mut::<Metabolism>(e) else {
        return;
    };
    let mask = changed_mask(&mut m, health);
    let full = m.needs_full_snapshot || m.dirty;
    m.needs_full_snapshot = false;
    m.dirty = false;
    if !full && mask == 0 {
        return;
    }
    let msg = if full {
        save_of(&m, health)
    } else {
        save_delta(&m, health, mask)
    };
    let (Some(conn), Some(id)) = (
        world.get::<Player>(e).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let name = world.resource::<StringPool>().get("UpdateMetabolism");
    let args = msg.to_bytes().unwrap_or_default();
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}
