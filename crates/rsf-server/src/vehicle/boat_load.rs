//! A loaded `MotorRowboat`'s `PostServerLoad`: the invalid-boat check one second on (its fuel
//! tank or storage unit child missing: `ActualDeath` a second later) and a dead boat's corpse
//! state (`Broken`, `ActualDeath` after `vehicle.boat_corpse_seconds`).

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;

use crate::base::flags::{self, BROKEN};
use crate::entity::invoke::{self, Invoke};

/// `vehicle.boat_corpse_seconds`
const BOAT_CORPSE_SECONDS: f32 = 300.0;

fn is_boat(world: &World, e: Entity) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is("MotorRowboat"))
}

/// port: MotorRowboat.PostServerLoad
#[crate::probe::hit]
pub fn post_load(world: &mut World, e: Entity) {
    if !is_boat(world, e) {
        return;
    }
    invoke::schedule(world, e, Invoke::CheckInvalidBoat, 1.0);
    if crate::combat::state::health(world, e) <= 0.0 {
        invoke::schedule(world, e, Invoke::BoatActualDeath, BOAT_CORPSE_SECONDS);
        // SendNetworkUpdate returns early while the save loads
        flags::set_local(world, e, BROKEN, true);
    }
}

/// port: MotorRowboat.CheckInvalidBoat — a prefab's fuel tank or storage unit not among the
/// children.
#[crate::probe::hit]
pub fn check_invalid_boat(world: &mut World, e: Entity) {
    let Some(info) = super::prefab(world, e).cloned() else { return };
    let missing = |world: &mut World, field: &str| {
        let wants = info.fields.vehicle.as_ref().is_some_and(|v| v.storages.iter().any(|(k, _)| k == field));
        wants && super::loot::child_storage(world, &info, e, field).is_none()
    };
    if missing(world, "fuelStoragePrefab") || missing(world, "storageUnitPrefab") {
        tracing::debug!(target: "rsf_server::validate", "Destroying invalid boat");
        invoke::schedule(world, e, Invoke::BoatActualDeath, 1.0);
    }
}

/// port: MotorRowboat.ActualDeath — `Kill(Gib)`.
#[crate::probe::hit]
pub fn actual_death(world: &mut World, e: Entity) {
    crate::entity::kill::kill_mode(world, e, DestroyMode::GIB);
}
