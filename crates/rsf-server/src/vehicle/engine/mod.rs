//! Engines, fuel and driver input of the families rsf-vehicle ports (docs/server/VEHICLES.md § Engines
//! and fuel): the model lives in [`Engine`], the world answers through [`env::WorldEnv`]. Fuel-powered
//! bikes, snowmobiles and modular cars (`car`: engine modules, `storage`: their parts' loadout).

pub mod attack;
pub mod boat;
pub mod boat_decay;
pub mod car;
pub mod crane;
mod dump;
mod entity_env;
pub(crate) mod env;
mod env_helpers;
mod fuel_env;
pub mod heli_flares;
mod heli_save;
mod ground;
pub mod horse;
mod horse_env;
mod modular_env;
mod mount_env;
mod human;
mod inputs;
pub mod kayak;
mod net;
pub mod pinned_wake;
pub mod rockets;
pub mod scenario;
pub mod storage;
mod tank;
pub mod torpedo;
pub mod train;
pub mod train_car;
pub mod train_damage;
pub mod train_phantom;
pub mod train_signal;
mod train_signal_fields;
pub mod train_track;
pub mod world_spline_port;
pub mod turret;
mod turret_aim;

use bevy_ecs::prelude::*;
use rsf_vehicle::{Kind, Vehicle};

use crate::base::flags;
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::truth::Prefabs;
use env::WorldEnv;

pub use boat::{boat_ai_gas, boat_ai_heartbeat, boat_ai_input, boat_ai_start_engine, boat_ai_stop_engine, boat_engine_toggle, on_rpc};
pub use inputs::{bike_fuel_and_sprint, driving_inputs, sub_inputs};
pub use tank::{TankUids, add_fuel, fuel_added, fuel_removed};
use tank::{defer_fuel_removal, tank_changes, vanilla_time_zero};

#[derive(Component, Debug, Clone)]
pub struct Engine(pub Vehicle);

/// The engine family's save parts: an engine storage's, a helicopter's `miniCopter` and its flares link.
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    storage::save(world, e, msg);
    heli_save::save(world, e, msg);
    heli_flares::save(world, e, msg);
}

/// port: GroundVehicle.InitShared's / PlayerHelicopter.InitShared's `VehicleEngineController` (Bike,
/// Snowmobile, ModularCar, minicopter and scrap heli: `Reserved4` starting) — the model, off; an
/// engine module's and an engine storage's own state. A helicopter's `lastEngineOnTime` is
/// `ServerInit`'s `realtimeSinceStartup` (`OnFlagsChanged` sets `Time.time`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    car::module_init(world, e);
    storage::server_init(world, e);
    heli_flares::server_init(world, e);
    train_car::server_init(world, e);
    train::init_alt_color(world, e);
    let Some(net) = world.get::<Networkable>(e).cloned() else { return };
    let Some(info) = world.resource::<Prefabs>().get(net.prefab_id) else { return };
    let kind = if info.is("Bike") {
        Kind::Bike
    } else if info.is("Snowmobile") {
        Kind::Snowmobile
    } else if info.is("ModularCar") {
        Kind::ModularCar
    } else if info.is("PlayerHelicopterWithFlares") || info.is("AttackHelicopter") {
        Kind::Heli
    } else if info.is("RHIB") {
        Kind::Rhib
    } else if info.is("MotorRowboat") {
        Kind::Rowboat
    } else if info.is("HotAirBalloon") {
        Kind::Balloon
    } else if info.is("BaseSubmarine") {
        Kind::Submarine
    } else if info.is("TrainEngine") {
        Kind::Train
    } else if info.is("DiverPropulsionVehicle") {
        Kind::Dpv
    } else if info.is("BatteringRam") {
        Kind::Ram
    } else if info.is("MagnetCrane") {
        Kind::Crane
    } else if info.is("Kayak") {
        // Kayak.ServerInit: `timeSinceLastUsed = 0`
        let kayak = rsf_vehicle::kayak::Kayak { last_used: crate::determinism::start::time(world), ..Default::default() };
        world.entity_mut(e).insert(Engine(Vehicle { id: net.id.0, kind: Kind::Kayak, kayak, ..Default::default() }));
        return kayak::server_init(world, e);
    } else {
        return;
    };
    let attack = info.is("AttackHelicopter");
    let Some(f) = info.fields.vehicle.as_ref().and_then(|v| v.engine).filter(|f| f.fuel_powered || f.human.is_some()) else { return };
    if !kind.has_controller() {
        let tug = info.is("Tugboat");
        // MotorRowboat.ServerInit: `timeSinceLastUsedFuel = 0`
        let last_used_fuel = crate::determinism::start::time(world);
        let boat = rsf_vehicle::boat::Boat { fuel_per_sec: f.max_fuel_per_sec, last_had_driver: vanilla_time_zero(world), tug, last_used_fuel, ..Default::default() };
        let balloon = boat::balloon_loaded(world, e);
        world.entity_mut(e).insert(Engine(Vehicle { id: net.id.0, kind, boat, balloon, ..Default::default() }));
        return;
    }
    if kind == Kind::ModularCar {
        car::check_enable_central_locking(world, e);
    }
    if kind == Kind::Dpv {
        // port: DiverPropulsionVehicle.ServerInit's InvokeRandomized(DPVDecay, Random.Range(30, 60), …): the draw
        crate::rand::unpinned_range(world, "DiverPropulsionVehicle.ServerInit", 30.0, 60.0);
    }
    let starting_flag = if kind == Kind::Heli { flags::RESERVED4 } else { flags::RESERVED1 };
    let now = crate::determinism::start::time(world);
    let v = Vehicle {
        id: net.id.0,
        kind,
        engine: rsf_vehicle::engine::EngineDef { startup_time: f.startup_time, starting_flag, waterlogged_point: f.waterlogged_point },
        ride: rsf_vehicle::ride::Ride {
            idle_fuel_per_sec: f.idle_fuel_per_sec,
            max_fuel_per_sec: f.max_fuel_per_sec,
            has_bell: f.has_bell,
            sprint: f.human.map(|(_, time, regen)| (time, regen)),
            sprint_left: 1.0,
            ..Default::default()
        },
        fuel: rsf_vehicle::fuel::FuelSystem {
            human: f.human.map(|(percent_food, ..)| rsf_vehicle::human::Human { vehicle: net.id.0, percent_food }),
            ..Default::default()
        },
        heli: rsf_vehicle::heli::Heli {
            fuel_per_sec: f.max_fuel_per_sec,
            lift_dot_max: f.lift_dot_max,
            flares: !attack,
            last_engine_on_time: crate::sim::real_time(world, now),
            last_push: now,
            attack: attack.then(|| {
                let zero = vanilla_time_zero(world);
                rsf_vehicle::attack_heli::Attack { failed_weapon_rpc: zero, failed_flare_rpc: zero, last_gunner_input: zero }
            }),
            ..Default::default()
        },
        sub: rsf_vehicle::sub::Sub {
            reload_time: f.reload_time,
            torpedo_fired: vanilla_time_zero(world),
            fail_rpc: vanilla_time_zero(world),
            // DiverPropulsionVehicle.ServerInit: `timeSinceLastUsed = 0`
            last_used: if kind == Kind::Dpv { now } else { now - f.auto_surface },
            ..rsf_vehicle::sub::Sub::new(now, f.idle_fuel_per_sec, f.max_fuel_per_sec, f.auto_surface)
        },
        train: train::model(world, e, &f),
        terrain: rsf_vehicle::terrain::Terrain::new(vanilla_time_zero(world), f.bad_terrain_drag),
        crane: if kind == Kind::Crane { crane::model(world, e, f.idle_fuel_per_sec, f.max_fuel_per_sec) } else { Default::default() },
        ..Default::default()
    };
    world.entity_mut(e).insert(Engine(v));
    if kind == Kind::ModularCar {
        crate::vehicle::car_body_live::create(world, e);
    }
}

/// Runs `f` on `e`'s model with live flags, tank and (a car's) modules, then keeps the model.
fn with_engine<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut WorldEnv, &mut Vehicle) -> R) -> Option<R> {
    let mut v = world.get::<Engine>(e)?.0.clone();
    v.flags = flags::get(world, e);
    let is_car = v.kind == Kind::ModularCar;
    let want = crate::vehicle::loot::fuel_storage_prefab(world, e);
    let kids = if want.is_some() || is_car { crate::children::parented_children(world, e) } else { Vec::new() };
    let tank = want.and_then(|w| crate::vehicle::loot::storage_among(world, &w, e, &kids));
    v.fuel.tank = tank.and_then(|t| world.get::<Networkable>(t)).map(|n| n.id.0);
    let refuelled = tank_changes(world, e, tank, &mut v);
    if is_car {
        v.car.modules = car::modules_among(world, &crate::vehicle::attached_modules::attached(world, e));
    }
    if refuelled && v.kind == Kind::Dpv {
        // DiverPropulsionVehicle.SetFuelUpdateInventoryCallback
        rsf_vehicle::dpv::send_client_fuel_info(&mut WorldEnv::new(world, e), &mut v);
    }
    let syncs = (v.kind == Kind::Train).then(|| train::refresh(world, e, &mut v));
    let r = f(&mut WorldEnv::new(world, e), &mut v);
    car::store_modules(world, &v);
    if let Some(old) = syncs { train::store_syncs(world, e, old, v.train.syncs) }
    world.get_mut::<Engine>(e)?.0 = v;
    Some(r)
}

/// The engine-driven vehicle `seat` belongs to (a car through its module).
fn engine_of(world: &World, seat: Entity) -> Option<Entity> {
    car::car_of(world, seat).or(Some(seat)).filter(|&v| world.get::<Engine>(v).is_some())
}

/// port: DiverPropulsionVehicle.OnPlayerMounted — `SendClientFuelInfo`; RidableHorse.PlayerMounted.
#[crate::probe::hit]
pub fn on_player_mounted(world: &mut World, seat: Entity) {
    if world.get::<Engine>(seat).is_some_and(|en| en.0.kind == Kind::Dpv) {
        with_engine(world, seat, |env, v| rsf_vehicle::dpv::send_client_fuel_info(env, v));
    }
    if let Some(h) = engine_of(world, seat).filter(|&h| world.get::<Engine>(h).is_some_and(|en| en.0.kind == Kind::Horse)) {
        with_engine(world, h, |env, v| rsf_vehicle::horse::player_mounted(env, v));
    }
}

/// port: BaseVehicleSeat.PlayerServerInput → the vehicle's `PlayerServerInput`.
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity, seat: Entity) {
    let Some(vehicle) = engine_of(world, seat) else { return };
    let (Some(input), Some(id)) = (net::input_of(world, player), world.get::<Networkable>(player).map(|n| n.id.0)) else { return };
    with_engine(world, vehicle, |env, v| rsf_vehicle::player_server_input(env, v, &input, id));
}

/// port: BaseVehicleSeat.LightToggle — the mounted vehicle's.
#[crate::probe::hit]
pub fn light_toggle(world: &mut World, vehicle: Entity, player: Entity) {
    let Some(id) = world.get::<Networkable>(player).map(|n| n.id.0) else { return };
    with_engine(world, vehicle, |env, v| rsf_vehicle::light_toggle(env, v, id));
}

/// port: ModularCar.PlayerDismounted — `driverSeatInputs.Remove(seat)`, `CheckEnableCentralLocking`.
#[crate::probe::hit]
pub fn player_dismounted(world: &mut World, seat: Entity) {
    let (Some(vehicle), Some(id)) = (engine_of(world, seat), world.get::<Networkable>(seat).map(|n| n.id.0)) else { return };
    match world.get::<Engine>(vehicle).map(|en| en.0.kind) {
        Some(Kind::Train) => return train::player_dismounted(world, vehicle),
        Some(Kind::Horse) => return with_engine(world, vehicle, |env, v| rsf_vehicle::horse::player_dismounted(env, v)).unwrap_or_default(),
        _ => {}
    }
    let Some(mut en) = world.get_mut::<Engine>(vehicle) else { return };
    if en.0.kind == Kind::ModularCar {
        rsf_vehicle::car::seat_dismounted(&mut en.0, id);
        car::check_enable_central_locking(world, vehicle);
    }
}

/// port: BaseMountable.FixedUpdateCycle — each frame the engine storages' polls; per 1/16 s fixed
/// step (`clocks::fixed`; `AllMountables` from the last registered: net id order, descending), engines on or off —
/// BaseVehicle's `Reserved7`, a car's modules' fuel burn (`VehicleModuleEngine.VehicleFixedUpdate`)
/// before its own `CheckEngineState`, a bike's or snowmobile's burn and check, a helicopter's, a
/// boat's, a submarine's and a train's step. Then the balloons' own `FixedUpdate` (a
/// MonoBehaviour's: after ServerMgr's, vanilla's census), then the magnet cranes' Animator (`crane_colliders`).
#[crate::probe::hit]
pub fn fixed_update(world: &mut World) {
    storage::poll(world);
    heli_flares::poll(world);
    crate::clocks::fixed::each_step(world, fixed_step);
}

fn fixed_step(world: &mut World, dt: f32) {
    #[cfg(feature = "physx")]
    crate::item_physics::physx::cars_before_fixed_update(world);
    let mut due: Vec<(u64, Entity, Kind)> = with_query::<(Entity, &Networkable, &Engine), (), _>(world, |q, w| q.iter(w).map(|(e, n, en)| (n.id.0, e, en.0.kind)).collect());
    due.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    // a replay's pinned bodies have no Engine; their VehicleFixedUpdate seat checks still run
    let mut bare: Vec<(u64, Entity)> =
        with_query::<(Entity, &Networkable), (With<crate::vehicle::Vehicle>, Without<Engine>), _>(world, |q, w| q.iter(w).map(|(e, n)| (n.id.0, e)).collect());
    bare.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    for (_, e) in bare {
        crate::vehicle::clipping::vehicle_fixed_update(world, e);
        crate::vehicle::base_vehicle::owner::check_safe_area(world, e);
        pinned_wake::fixed_step(world, e, dt);
    }
    let (balloons, mountables): (Vec<_>, Vec<_>) = due.into_iter().partition(|d| d.2 == Kind::Balloon);
    for (_, e, _) in mountables.into_iter().chain(balloons) {
        crate::vehicle::clipping::vehicle_fixed_update(world, e);
        crate::vehicle::base_vehicle::owner::check_safe_area(world, e);
        with_engine(world, e, |env, v| {
            match v.kind {
                Kind::Heli => return rsf_vehicle::heli::fixed_update(env, v),
                Kind::Rowboat | Kind::Rhib => return rsf_vehicle::boat::fixed_update(env, v),
                Kind::Balloon => return rsf_vehicle::boat::balloon_fixed_update(env, v),
                Kind::Submarine => return rsf_vehicle::sub::fixed_update(env, v),
                Kind::Dpv => return rsf_vehicle::dpv::fixed_update(env, v),
                Kind::Kayak => return rsf_vehicle::kayak::fixed_update(env, v),
                Kind::Horse => return rsf_vehicle::horse::fixed_update(env, v),
                Kind::Ram => return rsf_vehicle::ram::fixed_update(env, v),
                Kind::Crane => return crane::fixed_update(env, v),
                Kind::Train => {
                    rsf_vehicle::train::fixed_update(env, v);
                    return rsf_vehicle::complete_train::reset_update_tick(v);
                }
                Kind::ModularCar => rsf_vehicle::base::stationary_scope(env, v, false),
                _ => return rsf_vehicle::ride::fixed_update(env, v),
            }
            for i in (0..v.car.modules.len()).rev() {
                rsf_vehicle::car::module_fixed_update(env, v, i);
            }
            #[cfg(feature = "physx")]
            if v.kind == Kind::ModularCar {
                crate::vehicle::car_px::fixed_update(env, v);
            }
            rsf_vehicle::engine::check_engine_state(env, v);
            rsf_vehicle::terrain::fixed_update(env, v);
        });
    }
    crate::vehicle::crane_colliders::animator_step(world);
}

/// port: PlayerHelicopter.OnFlagsChanged for a change made outside the model (wheel flags, mount
/// flags): `lastEngineOnTime` while the engine is off.
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, new: i32) {
    let now = crate::determinism::start::time(world);
    let Some(mut en) = world.get_mut::<Engine>(e) else { return };
    if en.0.kind == Kind::Heli && rsf_vehicle::engine::state_from(&en.0.engine, new) == rsf_vehicle::engine::EngineState::Off {
        en.0.heli.last_engine_on_time = now;
    }
}

/// port: VehicleEngineController.FinishStartingEngine (the invoke).
#[crate::probe::hit]
pub fn finish_starting_engine(world: &mut World, e: Entity) {
    with_engine(world, e, |env, v| rsf_vehicle::engine::finish_starting_engine(env, v));
}
