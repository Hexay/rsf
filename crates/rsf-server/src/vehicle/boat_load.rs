//! A `MotorRowboat`'s death and load: `OnDied`'s corpse state (`Broken`, riders off after 10 s,
//! `ActualDeath` after `vehicle.boat_corpse_seconds`), and `PostServerLoad`'s invalid-boat check
//! one second on (its fuel tank or storage unit child missing: `ActualDeath` a second later).

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;

use crate::base::flags::{self, BROKEN};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::invoke;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex};

/// `vehicle.boat_corpse_seconds`
const BOAT_CORPSE_SECONDS: f32 = 300.0;
pub const CHECK_INVALID: &str = "MotorRowboat.CheckInvalidBoat";
pub const ACTUAL_DEATH: &str = "MotorRowboat.ActualDeath";
pub const DISMOUNT_ALL: &str = "BaseVehicle.DismountAllPlayers";
/// MotorRowboat.OnDied's `Invoke(DismountAllPlayers, 10f)`.
const DISMOUNT_DELAY: f32 = 10.0;

fn is_boat(world: &World, e: Entity) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is("MotorRowboat"))
}

/// port: MotorRowboat.get_IsDying
#[crate::probe::hit]
pub fn is_dying(world: &World, e: Entity) -> bool {
    flags::has(world, e, BROKEN)
}

/// port: MotorRowboat.PostServerLoad
#[crate::probe::hit]
pub fn post_load(world: &mut World, e: Entity) {
    // Gotcha: the vector bench's pre saves are live boats mid-call (a dying one is not Broken yet)
    if !is_boat(world, e) || world.contains_resource::<crate::persist::sleeper::LoadAwake>() {
        return;
    }
    invoke(world, e, Invoke::CheckInvalidBoat, 1.0);
    if crate::combat::state::health(world, e) <= 0.0 {
        enter_corpse_state(world, e);
        // SendNetworkUpdate returns early while the save loads
        flags::set_local(world, e, BROKEN, true);
    }
}

/// port: MotorRowboat.OnDied — once (`IsDying` = Broken): `Broken` with a network update,
/// `repair.enabled = false`, `Invoke(DismountAllPlayers, 10)`, the corpse state; no `Kill`. False
/// for other types.
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity) -> bool {
    if !is_boat(world, e) {
        return false;
    }
    if !is_dying(world, e) {
        flags::set(world, e, BROKEN, true);
        crate::combat::repair_enabled::disable(world, e);
        invoke(world, e, Invoke::DismountAllPlayers, DISMOUNT_DELAY);
        enter_corpse_state(world, e);
    }
    true
}

/// port: MotorRowboat.EnterCorpseState
#[crate::probe::hit]
fn enter_corpse_state(world: &mut World, e: Entity) {
    invoke(world, e, Invoke::BoatActualDeath, BOAT_CORPSE_SECONDS);
}

/// port: BaseVehicle.DismountAllPlayers — `OnDismountAll` (a boat AI's scientists), then each
/// mount point's `DismountAllPlayers`.
#[crate::probe::hit]
pub fn dismount_all_players(world: &mut World, v: Entity) {
    crate::spawn_group::boat_ai::kill_all_remaining_scientists(world, v);
    for (seat, _) in super::base_vehicle::all_mount_points(world, v) {
        super::dismount::dismount_all_players(world, seat);
    }
}

/// port: MotorRowboat.Load — `motorBoat`'s `(fuelStorageID, storageid)`: the fuel system's and
/// `storageUnitInstance`'s uids (`None`: no record).
#[crate::probe::hit]
pub fn load(world: &World, e: Entity) -> Option<(u64, u64)> {
    world.get::<Restored>(e).and_then(|r| r.0.motor_boat.as_deref()).map(|m| (m.fuel_storage_id.0, m.storageid.0))
}

/// port: MotorRowboat.Save — `motorBoat`: `storageUnitInstance.uid` and the fuel system's
/// `GetInstanceID()` (0 unset). Each is the live child, else the loaded record's.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    let Some((unit, fuel)) = saved_ids(world, e) else { return };
    msg.motor_boat = Some(Box::new(rsf_proto::generated::protobuf::Motorboat {
        storageid: rsf_proto::generated::global::NetworkableId(unit),
        fuel_storage_id: rsf_proto::generated::global::NetworkableId(fuel),
    }));
}

/// A `MotorRowboat`'s saved `(storageid, fuelStorageID)` (None: not one).
pub fn saved_ids(world: &World, e: Entity) -> Option<(u64, u64)> {
    if !super::prefab(world, e).is_some_and(|i| i.is("MotorRowboat")) {
        return None;
    }
    let saved = load(world, e);
    let fuel = world
        .get::<super::engine::Engine>(e)
        .and_then(|v| v.0.fuel.tank)
        .or_else(|| super::loot::fuel_storage_id(world, e))
        .or_else(|| saved.map(|s| s.0));
    let unit = super::loot::storage_id(world, e, "storageUnitPrefab").or_else(|| saved.map(|s| s.1));
    Some((unit.unwrap_or(0), fuel.unwrap_or(0)))
}

/// port: MotorRowboat.CheckInvalidBoat — a prefab's fuel tank or storage unit gone: the saved
/// `EntityRef` (`motorBoat.fuelStorageID` / `storageid`) not a live entity; a boat without that
/// record, not among the children (a deep-sea RHIB's storages need not be its children).
#[crate::probe::hit]
pub fn check_invalid_boat(world: &mut World, e: Entity) {
    // Gotcha: a running vanilla's save (`live_save`; vanilla checked at its own boot); an AI RHIB's
    // storages are not in it (hurt-fire-s33).
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        return;
    }
    let Some(info) = super::prefab(world, e).cloned() else { return };
    let saved = load(world, e);
    let missing = |world: &mut World, field: &str| {
        let wants = info.fields.vehicle.as_ref().is_some_and(|v| v.storages.iter().any(|(k, _)| k == field));
        let id = saved.map(|(fuel, unit)| if field == "fuelStoragePrefab" { fuel } else { unit });
        wants
            && match id {
                Some(id) => !world.resource::<NetIndex>().0.contains_key(&NetId(id)),
                None => super::loot::child_storage(world, &info, e, field).is_none(),
            }
    };
    let (fuel, unit) = (missing(world, "fuelStoragePrefab"), missing(world, "storageUnitPrefab"));
    if fuel || unit {
        let id = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
        tracing::debug!(target: "rsf_server::validate", "Destroying invalid boat {id} {} (fuel {fuel}, storage {unit}, saved {saved:?})", info.path);
        invoke(world, e, Invoke::BoatActualDeath, 1.0);
    }
}

/// port: MotorRowboat.ActualDeath — `Kill(Gib)`.
#[crate::probe::hit]
pub fn actual_death(world: &mut World, e: Entity) {
    crate::entity::kill::kill_mode(world, e, DestroyMode::GIB);
}
