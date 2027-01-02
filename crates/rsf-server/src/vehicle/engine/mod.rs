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
mod coaling_bounds;
mod coaling_fields;
pub mod coaling_tower;
pub mod coaling_unload;
pub mod fuel_env;
pub mod heli_flares;
mod heli_save;
mod ground;
pub mod ground_save;
mod ground_env;
pub mod horse;
pub mod horse_ground;
mod horse_env;
mod modular_env;
mod mount_env;
mod human;
mod init;
mod inputs;
pub mod kayak;
mod net;
pub mod pinned_wake;
pub mod rhib_release;
pub mod rockets;
pub mod scenario;
#[cfg(feature = "physx")]
pub(super) mod siege;
pub mod storage;
mod tank;
pub mod torpedo;
mod track_curve;
pub mod track_join;
pub mod tracks_of_map;
pub mod train;
pub mod train_barricade;
pub mod train_car;
pub mod train_couple;
pub mod train_damage;
pub mod train_decay;
mod train_end_fields;
mod train_fields;
mod train_hit;
mod train_invoke;
pub mod train_leave;
pub mod train_move;
pub mod train_phantom;
mod train_scenario;
pub mod train_sets;
pub mod train_shunt;
pub mod train_signal;
mod train_signal_fields;
pub mod train_tick;
pub mod train_track;
pub mod wagon_crates;
pub mod wagon_loot;
pub mod world_spline_port;
pub mod turret;
mod turret_aim;

use bevy_ecs::prelude::*;
use rsf_vehicle::{Kind, Vehicle};

use crate::base::flags;
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::vehicle::ground_damage;
use env::WorldEnv;

pub use boat::{boat_ai_gas, boat_ai_heartbeat, boat_ai_input, boat_ai_start_engine, boat_ai_stop_engine, boat_engine_toggle, on_rpc};
pub use init::server_init;
pub use inputs::{bike_fuel_and_sprint, driving_inputs, sub_inputs};
pub use tank::{TankUids, add_fuel, fuel_added, fuel_removed};
use tank::tank_changes;
pub(super) use tank::vanilla_time_zero;

#[derive(Component, Debug, Clone)]
pub struct Engine(pub Vehicle);

/// The engine family's save parts: an engine storage's, a helicopter's `miniCopter` and its flares link.
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    storage::save(world, e, msg);
    heli_save::save(world, e, msg);
    heli_save::attack_save(world, e, msg);
    heli_flares::save(world, e, msg);
}

/// Runs `f` on `e`'s model with live flags, tank and (a car's) modules, then keeps the model.
pub(super) fn with_engine<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut WorldEnv, &mut Vehicle) -> R) -> Option<R> {
    let mut v = world.get::<Engine>(e)?.0.clone();
    v.flags = flags::get(world, e);
    let is_car = v.kind == Kind::ModularCar;
    let want = crate::vehicle::loot::fuel_storage_prefab(world, e);
    let kids = if want.is_some() || is_car { crate::children::parented_children(world, e) } else { Vec::new() };
    let tank = want.and_then(|w| crate::vehicle::loot::storage_among(world, &w, e, &kids));
    v.fuel.tank = tank.and_then(|t| world.get::<Networkable>(t)).map(|n| n.id.0);
    let refuelled = !v.kind.is_siege() && tank_changes(world, e, tank, &mut v);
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
    if let Some(k) = engine_of(world, seat).filter(|&k| world.get::<Engine>(k).is_some_and(|en| en.0.kind == Kind::Kayak)) {
        kayak::on_player_mounted(world, k);
    }
    // a replay's pinned horse sends vanilla's UpdateClients runs (track::UpdatePins), this forced one among them
    let pinned = |h: Entity| world.get::<crate::vehicle::track::UpdatePins>(h).is_some();
    if let Some(h) = engine_of(world, seat).filter(|&h| world.get::<Engine>(h).is_some_and(|en| en.0.kind == Kind::Horse) && !pinned(h)) {
        with_engine(world, h, |env, v| rsf_vehicle::horse::player_mounted(env, v));
    }
    if let Some(h) = crate::vehicle::vehicle_of(world, seat).filter(|&h| world.get::<Engine>(h).is_some_and(|en| en.0.kind == Kind::Horse)) {
        crate::vehicle::horse_hitch::try_leave_hitch(world, h);
        if crate::emit::live::getters::horse_is_leading(world, h) {
            crate::vehicle::horse_lead::set_leading(world, h, None);
        }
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

/// Each frame: the engine storages' and heli flares' polls, then `fixed_step` per 1/16 s fixed step (`clocks::fixed`).
pub fn fixed_update(world: &mut World) {
    storage::poll(world);
    heli_flares::poll(world);
    crate::clocks::fixed::each_step(world, |w, _| fixed_step(w));
}

/// port: BaseMountable.FixedUpdateCycle — in ServerMgr.FixedUpdate, so only on frames with a fixed step.
/// `AllMountables` from the last registered (net id order, descending), engines on or off: BaseVehicle's
/// `Reserved7`, a car's modules' fuel burn (`VehicleModuleEngine.VehicleFixedUpdate`) before its own
/// `CheckEngineState`, a bike's or snowmobile's burn and check, a helicopter's, a boat's, a submarine's and a
/// train's step. Then the balloons' own `FixedUpdate` (a MonoBehaviour's: after ServerMgr's, vanilla's census),
/// then the magnet cranes' Animator (`crane_colliders`) and the car lifts' FixedUpdate.
#[crate::probe::hit]
fn fixed_step(world: &mut World) {
    #[cfg(feature = "physx")]
    crate::item_physics::physx::cars_before_fixed_update(world);
    let mut due: Vec<(u64, Entity, Kind)> = with_query::<(Entity, &Networkable, &Engine), (), _>(world, |q, w| q.iter(w).map(|(e, n, en)| (n.id.0, e, en.0.kind)).collect());
    // a replay's pinned bodies have no Engine; their VehicleFixedUpdate seat checks still run
    let mut bare: Vec<(u64, Entity)> =
        with_query::<(Entity, &Networkable), (With<crate::vehicle::Vehicle>, Without<Engine>), _>(world, |q, w| q.iter(w).map(|(e, n)| (n.id.0, e)).collect());
    // a wagon we move takes its turn among the engines
    bare.retain(|&(id, e)| {
        let wagon = train_move::simulated(world, e);
        if wagon {
            due.push((id, e, Kind::Train));
        }
        !wagon
    });
    due.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    bare.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    for (_, e) in bare {
        crate::vehicle::clipping::vehicle_fixed_update(world, e);
        crate::vehicle::base_vehicle::owner::check_safe_area(world, e);
        crate::vehicle::sliding_windows::fixed_update(world, e);
        pinned_wake::fixed_step(world, e, crate::item_physics::FIXED_DT);
        crate::vehicle::parachute_step::fixed_step(world, e);
    }
    let (balloons, mountables): (Vec<_>, Vec<_>) = due.into_iter().partition(|d| d.2 == Kind::Balloon);
    for (_, e, kind) in mountables.into_iter().chain(balloons) {
        if kind == Kind::Crane {
            crane::vehicle_fixed_update(world, e);
        } else {
            crate::vehicle::switched_colliders::around_step(world, e, kind, |world| vehicle_fixed_update(world, e, kind));
        }
        #[cfg(feature = "physx")]
        crate::item_physics::physx::wheel_ids::after_update(world, e);
    }
    train_sets::reset_update_ticks(world);
    #[cfg(feature = "physx")]
    crate::vehicle::siege_raise::fixed_step(world);
    crate::vehicle::crane_colliders::animator_step(world);
    crate::deployable::car_lift::fixed_step(world);
    crate::deployable::market::drone_step::fixed_step(world);
    // the physics step's trigger callbacks; TODO(exact): before mlrs, sam and weapons' FixedUpdate, vanilla's after all of them
    train_couple::trigger_step(world);
    coaling_tower::trigger_step(world);
}

fn vehicle_fixed_update(world: &mut World, e: Entity, kind: Kind) {
    crate::vehicle::clipping::vehicle_fixed_update(world, e);
    crate::vehicle::base_vehicle::owner::check_safe_area(world, e);
    if kind == Kind::Train && world.get::<Engine>(e).is_none() {
        return train_tick::wagon_fixed_update(world, e);
    }
    if kind == Kind::ModularCar {
        crate::vehicle::modular_car::lift_hold::fixed_update(world, e);
        crate::vehicle::sliding_windows::fixed_update(world, e);
    }
    if !ground_damage::base_fixed_update(world, e, kind) {
        return;
    }
    with_engine(world, e, |env, v| {
        match v.kind {
            Kind::Heli => return rsf_vehicle::heli::fixed_update(env, v),
            Kind::Rowboat | Kind::Rhib => return rsf_vehicle::boat::fixed_update(env, v),
            Kind::Balloon => return rsf_vehicle::boat::balloon_fixed_update(env, v),
            Kind::Submarine => return rsf_vehicle::sub::fixed_update(env, v),
            Kind::Dpv => return rsf_vehicle::dpv::fixed_update(env, v),
            Kind::Kayak => return rsf_vehicle::kayak::fixed_update(env, v),
            Kind::Horse => return rsf_vehicle::horse::fixed_update(env, v),
            #[cfg(feature = "physx")]
            Kind::Ram if crate::item_physics::physx::cars::state(env.world, env.e).is_some() => return crate::vehicle::ram_px::fixed_update(env, v),
            Kind::Ram => return rsf_vehicle::ram::fixed_update(env, v),
            #[cfg(feature = "physx")]
            Kind::Catapult | Kind::Ballista | Kind::SiegeTower => return siege::fixed_update(env, v),
            Kind::Train => {
                rsf_vehicle::train::fixed_update(env, v);
                return rsf_vehicle::complete_train::reset_update_tick(v);
            }
            Kind::ModularCar => {}
            #[cfg(feature = "physx")]
            Kind::Bike if crate::vehicle::bike_px::simulated(env.world, env.e) => return crate::vehicle::bike_px::fixed_update(env, v),
            #[cfg(feature = "physx")]
            Kind::Snowmobile if crate::item_physics::physx::cars::state(env.world, env.e).is_some() => return crate::vehicle::snowmobile_px::fixed_update(env, v),
            _ => return rsf_vehicle::ride::fixed_update(env, v),
        }
        for i in (0..v.car.modules.len()).rev() {
            rsf_vehicle::car::module_fixed_update(env, v, i);
        }
        #[cfg(feature = "physx")]
        let speed = (v.kind == Kind::ModularCar).then(|| crate::vehicle::car_px::fixed_update(env, v)).flatten();
        rsf_vehicle::engine::check_engine_state(env, v);
        rsf_vehicle::terrain::fixed_update(env, v);
        #[cfg(feature = "physx")]
        if v.kind == Kind::ModularCar {
            crate::vehicle::car_stuck::put_back(env, v, speed);
            crate::vehicle::car_com::refresh(env, v);
        }
    });
    // its own step can kill it (drowning, a fall)
    if kind == Kind::Horse && world.get_entity(e).is_ok() {
        crate::vehicle::horse_lead::pull(world, e);
        // ServerFlagsChanged: a horse that swims lets go
        #[cfg(feature = "physx")]
        if crate::base::flags::has(world, e, crate::base::flags::RESERVED13) {
            crate::vehicle::horse_tow::tow_detach(world, e);
        }
    }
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
