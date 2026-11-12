//! Engines, fuel and driver input of the families crate rsf-vehicle ports (docs/server/VEHICLES.md
//! § Engines and fuel): the vehicle's model lives in [`Engine`], the world answers through
//! [`env::WorldEnv`]. Fuel-powered bikes and snowmobiles; modular cars wait for
//! `EngineStorage.RefreshLoadoutData` (their engines' `isUsable` and boosts).

mod env;

use bevy_ecs::prelude::*;
use rsf_vehicle::{Kind, Vehicle};

use crate::base::flags;
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::truth::Prefabs;
use env::WorldEnv;

#[derive(Component, Debug, Clone)]
pub struct Engine(pub Vehicle);

/// port: GroundVehicle.InitShared's `VehicleEngineController` (Bike, Snowmobile) — the model, off.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(net) = world.get::<Networkable>(e).cloned() else { return };
    let Some(info) = world.resource::<Prefabs>().get(net.prefab_id) else { return };
    let kind = if info.is("Bike") {
        Kind::Bike
    } else if info.is("Snowmobile") {
        Kind::Snowmobile
    } else {
        return;
    };
    let Some(f) = info.fields.vehicle.as_ref().and_then(|v| v.engine).filter(|f| f.fuel_powered) else { return };
    let v = Vehicle {
        id: net.id.0,
        kind,
        engine: rsf_vehicle::engine::EngineDef { startup_time: f.startup_time, starting_flag: flags::RESERVED1, waterlogged_point: f.waterlogged_point },
        ride: rsf_vehicle::ride::Ride { idle_fuel_per_sec: f.idle_fuel_per_sec, max_fuel_per_sec: f.max_fuel_per_sec, has_bell: f.has_bell, ..Default::default() },
        ..Default::default()
    };
    world.entity_mut(e).insert(Engine(v));
}

/// Runs `f` on `e`'s model with live flags and tank, then keeps the model.
fn with_engine<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut WorldEnv, &mut Vehicle) -> R) -> Option<R> {
    let mut v = world.get::<Engine>(e)?.0.clone();
    v.flags = flags::get(world, e);
    v.fuel.tank = crate::vehicle::loot::fuel_storage(world, e).and_then(|t| world.get::<Networkable>(t)).map(|n| n.id.0);
    let r = f(&mut WorldEnv { world, e }, &mut v);
    world.get_mut::<Engine>(e)?.0 = v;
    Some(r)
}

/// port: BaseVehicleSeat.PlayerServerInput → the vehicle's `PlayerServerInput`.
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity, seat: Entity) {
    let Some(vehicle) = crate::vehicle::vehicle_of(world, seat).filter(|&v| world.get::<Engine>(v).is_some()) else { return };
    let (Some(input), Some(id)) = (env::input_of(world, player), world.get::<Networkable>(player).map(|n| n.id.0)) else { return };
    with_engine(world, vehicle, |env, v| rsf_vehicle::player_server_input(env, v, &input, id));
}

/// port: Bike/Snowmobile.VehicleFixedUpdate's engine tail (fuel burn, `CheckEngineState`) on
/// vanilla's 1/16 s steps, in net id order.
#[crate::probe::hit]
pub fn fixed_update(world: &mut World) {
    let time = crate::determinism::start::time(world);
    if (f64::from(time) * 16.0).fract() != 0.0 {
        return;
    }
    let mut due: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &Engine), (), _>(world, |q, w| q.iter(w).map(|(e, n, _)| (n.id.0, e)).collect());
    due.sort_unstable();
    for (_, e) in due {
        with_engine(world, e, |env, v| rsf_vehicle::ride::fixed_update(env, v));
    }
}

/// port: VehicleEngineController.FinishStartingEngine (the invoke).
#[crate::probe::hit]
pub fn finish_starting_engine(world: &mut World, e: Entity) {
    with_engine(world, e, |env, v| rsf_vehicle::engine::finish_starting_engine(env, v));
}
