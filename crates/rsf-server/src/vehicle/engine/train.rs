//! Train engines (workcart, locomotive) on crate rsf-vehicle's `train` (docs/server/VEHICLES.md
//! § Trains): the model from the prefab and the save, the hazard check invoke, the dismount hook.

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_vehicle::Vehicle;
use rsf_vehicle::train::Train;

use crate::entity::{invoke_handler, sync_vars};
use crate::persist::load::SavedRecord;
use crate::truth::vehicle_engine::EngineFields;

/// The `CheckForHazards` invoke's handler key.
pub const HAZARDS: &str = "TrainEngine.CheckForHazards";

/// port: TrainEngine.InitShared's controller (1 s startup on the prefab's `engineStartupTime`) and
/// `Load`'s throttle; the body's mass is not in the truth dump, so the track speed is the body's
/// (`Env::pinned_track_speed`).
#[crate::probe::hit]
pub fn model(world: &World, e: Entity, f: &EngineFields) -> Train {
    let saved = world.get::<SavedRecord>(e).and_then(|r| r.0.train_engine.as_ref().map(|t| t.throttle_setting));
    let body = crate::vehicle::prefab(world, e).and_then(|i| i.components.rigidbodies.iter().find(|b| b.path.is_empty()));
    Train {
        mass: body.and_then(|b| b.mass).unwrap_or(0.0),
        damping: body.and_then(|b| b.drag).unwrap_or(0.0),
        throttle: saved.unwrap_or(rsf_vehicle::train::ZERO),
        idle_fuel_per_sec: f.idle_fuel_per_sec,
        max_fuel_per_sec: f.max_fuel_per_sec,
        engine_force: f.engine_force,
        max_speed: f.max_speed,
        slowed_max_vel: f.slowed_max_vel,
        health_fraction: 1.0,
        syncs: saved_syncs(world, e),
        ..Default::default()
    }
}

/// port: TrainEngine.InitShared (server) — `Flag_AltColor` (`Reserved9`) on a net-id-seeded coin.
#[crate::probe::hit]
pub fn init_alt_color(world: &mut World, e: Entity) {
    let Some(net) = world.get::<crate::entity::Networkable>(e) else { return };
    let (id, prefab) = (net.id.0, net.prefab_id);
    if !world.resource::<crate::truth::Prefabs>().get(prefab).is_some_and(|i| i.is("TrainEngine")) {
        return;
    }
    let alt = crate::gather::tree::seed_range(id as u32, 0, 2) == 0;
    crate::base::flags::set(world, e, crate::base::flags::RESERVED9, alt);
}

/// `AutoLoadSyncVars`: the three ints (`syncVars`), else their defaults.
fn saved_syncs(world: &World, e: Entity) -> [i32; 3] {
    let int = |b: &[u8], i: usize| b.get(i * 4..i * 4 + 4).and_then(|s| s.try_into().ok()).map_or(0, i32::from_le_bytes);
    sync_vars::bytes(world, e).map_or([0; 3], |b| [int(b, 0), int(b, 1), int(b, 2)])
}

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 12).then(|| vec![0..4, 4..8, 8..12])
}

/// The live `healthFraction` before a model call; the sync vars as they stand.
pub fn refresh(world: &World, e: Entity, v: &mut Vehicle) -> [i32; 3] {
    let max = crate::combat::health_port::max_health(world, e);
    if max > 0.0 {
        v.train.health_fraction = crate::combat::state::health(world, e) / max;
    }
    v.train.syncs
}

/// port: TrainEngine.FuelAmountSync (queued) and LinedUpToUnloadSync (sent at
/// once) setters, for the vars a model call changed.
/// port: TrainEngine.NumConnectedCarsSync
#[crate::probe::hit]
pub fn store_syncs(world: &mut World, e: Entity, old: [i32; 3], new: [i32; 3]) {
    if old == new {
        return;
    }
    let Some(mut rec) = world.get_mut::<crate::entity::saved::Restored>(e) else { return };
    let Some(base) = rec.0.base_entity.as_deref_mut() else { return };
    let b = base.sync_vars.get_or_insert_with(Vec::new);
    b.resize(b.len().max(12), 0);
    for (i, x) in new.iter().enumerate() {
        b[i * 4..i * 4 + 4].copy_from_slice(&x.to_le_bytes());
    }
    for id in 0..3u8 {
        if old[id as usize] == new[id as usize] {
            continue;
        }
        if id < 2 {
            sync_vars::queue(world, e, id, layout);
        } else {
            sync_vars::send_now(world, e, id, layout);
        }
    }
}

/// `InvokeRandomized(CheckForHazards, 0, 1, 0.1)` / `CancelInvoke` (lockstep's handler only).
pub fn schedule_hazards(world: &mut World, e: Entity, on: bool) {
    if on {
        invoke_handler::invoke_randomized(world, e, HAZARDS, 0.0, 1.0, 0.1);
    } else {
        invoke_handler::cancel_invoke(world, e, HAZARDS);
    }
}

/// port: TrainCar.PlayerIsOnPlatform
#[crate::probe::hit]
fn player_is_on_platform(world: &World, e: Entity, player: Entity) -> bool {
    crate::parent::of(world, player).is_some_and(|p| p.entity == e)
}

fn fields(world: &World, e: Entity) -> Option<&EngineFields> {
    crate::vehicle::prefab(world, e)?.fields.vehicle.as_ref()?.engine.as_ref()
}

/// port: TrainEngine.CanMount — any other vehicle is no business of it.
#[crate::probe::hit]
pub fn can_mount(world: &World, e: Entity, player: Entity) -> bool {
    let bound = crate::deployable::ctx::is(world, e, "TrainEngine") && fields(world, e).is_some_and(|f| f.mount_from_platform);
    !bound || player_is_on_platform(world, e, player)
}

/// port: TrainEngine.CanBeLooted — the engine is alive here.
#[crate::probe::hit]
pub fn can_be_looted(world: &World, e: Entity, player: Entity) -> bool {
    if crate::entity::player_flags::is_mounted(world, player) {
        return false;
    }
    let anywhere = !fields(world, e).is_some_and(|f| f.loot_from_platform) && crate::vehicle::hurt_tick::user_speed(world, e).abs() < 2.0;
    anywhere || player_is_on_platform(world, e, player)
}

/// port: TrainEngine.CheckForHazards (the invoke).
#[crate::probe::hit]
pub fn check_for_hazards(world: &mut World, e: Entity) {
    super::with_engine(world, e, |env, v| rsf_vehicle::train::check_for_hazards(env, v));
}

/// port: TrainEngine.PlayerDismounted
#[crate::probe::hit]
pub fn player_dismounted(world: &mut World, e: Entity) {
    super::with_engine(world, e, |env, v| rsf_vehicle::train::player_dismounted(env, v));
}
