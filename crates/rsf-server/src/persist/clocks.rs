//! The time-relative fields of loaded records no system here runs: each type's `Save` writes a
//! `TimeSince`/`TimeUntil` (or a clock) against `cachedTime`, so a record that loaded with a value
//! saves it moved on by the time since the load. A type whose system gets ported owns its field
//! and leaves this table.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::clocks::save_clock;
use crate::entity::save::SaveInfo;
use crate::truth::Prefabs;

/// `Time.time` and `realtimeSinceStartup` when the save loaded.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct LoadedAt {
    pub time: f32,
    pub real: f32,
}

/// `LivestockAnimal.DungTimerId`.
const DUNG_TIMER: i32 = 4;

/// `cachedTime.FixedTime` at `time`: inside a fixed step that step's time, else the last whole
/// `fixedDeltaTime` step of ours' fixed clock (`clocks::fixed`, phase 0).
/// TODO(exact): vanilla's grid phase is per process (capture r2's is 1/32) and no capture records it.
pub(crate) fn fixed_time(world: &World, time: f32) -> f32 {
    if let Some(now) = world.get_resource::<crate::clocks::fixed::FixedSteps>().and_then(|s| s.now) {
        return now;
    }
    let dt = crate::weapons::flight::FIXED_DT;
    ((f64::from(time) / f64::from(dt)).floor() * f64::from(dt)) as f32
}

/// A loaded record's clock fields at `info`'s save.
pub fn advance(world: &World, info: SaveInfo, rec: &mut ProtoEntity) {
    let at = world.get_resource::<LoadedAt>().copied();
    // the running timers are saved whether or not the world (or this record) came from a save
    livestock_timers(world, info, at.map_or(0.0, |a| info.time - a.time), rec);
    let Some(at) = at else {
        return;
    };
    let dt = info.time - at.time;
    let real_dt = crate::sim::real_time(world, info.time) - at.real;
    // BaseBoat.Save: `shoreDriftTimer.PassedSince`.
    if let Some(b) = rec.base_boat.as_mut() {
        b.shore_drift_timer_value += dt;
    }
    // HotAirBalloon.Save: `sinceLastBlast.PassedSince` (a balloon ours runs: `engine::boat::save_balloon` overwrites it).
    if let Some(h) = rec.hot_air_balloon.as_mut() {
        h.since_last_blast += dt;
    }
    // Bike.Save: `GetNetworkTime` (BaseVehicle: `FixedTime`), only `hasSidecar` (so saved non-zero).
    if let Some(b) = rec.bike.as_mut().filter(|b| b.time != 0.0) {
        b.time = fixed_time(world, info.game_time(world));
    }
    // BatteringRam.Save: `GetNetworkTime` (FixedTime), always.
    if let Some(r) = rec.battering_ram.as_mut() {
        r.time = fixed_time(world, info.game_time(world));
    }
    // InvisibleVendingMachine.Save: `nextOrderRefresh.LeftFrom`.
    if let Some(v) = rec.npc_vending_machine.as_mut() {
        v.next_refresh -= dt;
    }
    // ResearchTable.Save: `researchFinishedTime − RealTimeSinceStartup`.
    let uid = rec.base_networkable.as_deref().map_or(0, |n| n.uid.0);
    let table = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(uid)).copied();
    let ran = table.is_some_and(|e| crate::blueprints::research::finished_time(world, e).is_some());
    if let Some(r) = rec.research_table.as_mut().filter(|_| !ran) {
        let left = r.research_time_left;
        let rt = |t| save_clock::save_realtime(world, uid, t);
        let ours = || (left + at.real) - info.real_time(world);
        r.research_time_left = save_clock::real_until_left(rt, left, at.time, info.time).unwrap_or_else(ours);
    }
    // BuriedItems.Save: `ExpiryTime − UtcNow` in ms (`Load` re-bases it on UtcNow); an item past
    // it is pruned (`PruneExpiredItems`).
    if let Some(b) = rec.buried_item_storage.as_mut() {
        let ms = (f64::from(real_dt) * 1000.0).round() as i64; // as-ok: our save clock
        b.buried_items.retain_mut(|i| {
            i.expiry_time_diff -= ms;
            i.expiry_time_diff > 0
        });
    }
    // HalloweenDungeon.Save: `secondsUsed` (once started) and `timeAlive`, which its `Update`
    // adds `deltaTime` to: the recorded frames' f32 sum, else the span.
    let dungeon = rec
        .base_networkable
        .as_deref()
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("HalloweenDungeon"));
    let alive = |v: f32| save_clock::frame_sum(world, at.time, info.time, v).unwrap_or(v + dt);
    if let Some(io) = rec.io_entity.as_mut().filter(|_| dungeon) {
        if io.generic_float1 > 0.0 {
            io.generic_float1 = alive(io.generic_float1);
        }
        io.generic_float2 = alive(io.generic_float2);
    }
}

/// The loaded record's clock fields that a viewer's snapshot also carries: InvisibleVendingMachine.Save's
/// `nextOrderRefresh.LeftFrom`. TODO(exact): the others `advance` moves on for the disk only.
pub fn advance_network(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(v) = msg.npc_vending_machine.as_mut()
        && let Some(at) = world.get_resource::<LoadedAt>()
        && world.get::<super::disk::DiskOnly>(e).is_some()
    {
        // lockstep's `Time.time` is 0 from the load to its start frame
        let lockstep = world.contains_resource::<crate::determinism::start::StartFrame>();
        v.next_refresh -= if lockstep { info.game_time(world) } else { info.time - at.time };
    }
}

/// `LivestockAnimal.Save`'s `timers.Save`: the running ones, `RemainingFrom`; a loaded
/// record's others moved on by `dt` since the load. A dung timer that ran out restarts
/// (`clocks::dung_restart`) where it stood.
fn livestock_timers(world: &World, info: SaveInfo, dt: f32, rec: &mut ProtoEntity) {
    let uid = rec.base_networkable.as_deref().map_or(0, |n| n.uid.0);
    let Some(l) = rec.livestock_animal.as_mut() else { return };
    let dung = crate::clocks::dung_restart(world, uid, info.time);
    l.timers.retain_mut(|t| {
        match dung.filter(|_| t.id == DUNG_TIMER) {
            Some((at, len)) => t.remaining = ((at + len) - info.time).max(0.0),
            None => t.remaining -= dt,
        }
        t.remaining > 0.0
    });
    crate::livestock::dung::save(world, uid, info.time, &mut l.timers);
    crate::livestock::age::save(world, uid, info.time, &mut l.timers);
    crate::livestock::milk::save(world, uid, info.time, &mut l.timers);
}
