//! `Kayak`'s server side: `ServerInit`'s invokes and `BoatDecay` (the model: `rsf_vehicle::kayak`).

use bevy_ecs::prelude::*;

use super::Engine;
use crate::clocks::decay::{BOAT_DECAY_TICK, boat_minutes, water_vehicle_decay};
use crate::entity::invoke_handler::invoke_randomized;

pub const DECAY: &str = "Kayak.BoatDecay";
pub const LOW_PRIORITY: &str = "Kayak.LowPriorityCheck";

/// port: Kayak.ServerInit — `InvokeRandomized(BoatDecay, Random.Range(30, 60), 60, 6)` and
/// `InvokeRandomized(LowPriorityCheck, 0, 5, 2.5)`; `timeSinceLastUsed = 0` is the model's
/// (`engine::server_init`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let first = crate::rand::unpinned_range(world, "Kayak.ServerInit", 30.0, 60.0);
    invoke_randomized(world, e, DECAY, first, 60.0, 6.0);
    invoke_randomized(world, e, LOW_PRIORITY, 0.0, 5.0, 2.5);
}

/// port: Kayak.BoatDecay — `WaterVehicleDecay(this, 60, timeSinceLastUsed, MotorRowboat's
/// decay convars, preventDecayIndoors)`.
#[crate::probe::hit]
pub fn boat_decay(world: &mut World, e: Entity) {
    let Some(last_used) = world.get::<Engine>(e).map(|en| en.0.kayak.last_used) else { return };
    let since = crate::determinism::start::time(world) - last_used;
    let m = boat_minutes(world, "motorrowboat");
    let prevent = super::boat_decay::prevent_decay_indoors(world, e);
    water_vehicle_decay(world, e, BOAT_DECAY_TICK, since, m.outside, m.deep, m.start_delay, prevent);
}

/// port: Kayak.LowPriorityCheck — `buoyancy.LowPriorityCheck(AnyMounted())`; without PhysX a kayak has no Buoyancy.
#[crate::probe::hit]
pub fn low_priority_check(world: &mut World, e: Entity) {
    #[cfg(feature = "physx")]
    {
        let ridden = super::car::seats(world, e).into_iter().any(|s| crate::vehicle::mount::mounted_on(world, s).is_some());
        crate::item_physics::physx::kayak::low_priority_check(world, e, ridden);
    }
    #[cfg(not(feature = "physx"))]
    let _ = (world, e);
}

/// port: Kayak.OnPlayerMounted — `buoyancy.LowPriorityCheck(true)`. TODO(exact): its achievement's TravelDistanceUpdate.
#[crate::probe::hit]
pub fn on_player_mounted(world: &mut World, e: Entity) {
    #[cfg(feature = "physx")]
    crate::item_physics::physx::kayak::low_priority_check(world, e, true);
    #[cfg(not(feature = "physx"))]
    let _ = (world, e);
}

fn kayak_engine(world: &World, e: Entity) -> Option<&rsf_vehicle::Vehicle> {
    world.get::<Engine>(e).map(|en| &en.0).filter(|v| v.kind == rsf_vehicle::Kind::Kayak)
}

crate::probe::inventory::submit! {
    // a TimeSince: the Time.time it was zeroed at
    crate::watch::Field {
        path: "timeSinceLastUsed",
        read: |w, e| kayak_engine(w, e).map(|v| crate::probe::V::F32(v.kayak.last_used)),
        set: Some(|w, e, v| {
            let t = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            kayak_engine(w, e).ok_or("no kayak model")?;
            w.get_mut::<Engine>(e).ok_or("no kayak model")?.0.kayak.last_used = t;
            Ok(())
        }),
    }
}

crate::probe::inventory::submit! {
    // only PrepareForTutorialCinematic sets it; ours runs no tutorial
    crate::watch::Field { path: "inCinematic", read: |w, e| kayak_engine(w, e).map(|_| crate::probe::V::Bool(false)), set: None }
}
