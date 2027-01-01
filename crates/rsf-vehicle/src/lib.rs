//! Vanilla's vehicle engines, fuel and driver input, engine-free (docs/server/VEHICLES.md § Engines
//! and fuel): `EntityFuelSystem`, `VehicleEngineController`, each family's `PlayerServerInput`
//! decisions and engine requirements. Rigid bodies, wheels and water are the engine's ([`env::Env`]).
//! [`vector`] checks every port against the trace-oracle vectors under data/vectors
//! (docs/net/PROBES.md § Vectors).

pub mod attack_heli;
pub mod air_misc_port;
pub mod balloon;
pub mod balloon_lift;
pub mod base;
pub mod bike_port;
pub mod bike_stab_port;
pub mod body_sleep;
pub mod boat;
pub mod boat_ai;
pub mod boat_ai_states;
pub mod boat_ai_port;
pub mod boat_tick;
pub mod boat_port;
pub mod cargo_ship_port;
pub mod inflatable_port;
pub mod buoyancy;
pub mod ground_tick;
pub mod train_collide;
pub mod car;
pub mod car_physics;
pub mod car_physics_update;
pub mod car_save;
pub mod car_tyres;
pub mod car_tick;
pub mod dpv;
pub mod dpv_drive;
pub mod engine;
pub mod engine_storage;
pub mod env;
pub mod fuel;
pub mod fuel_misc_port;
pub mod heli;
pub mod heli_move;
pub mod horse;
pub mod horse_drive;
pub mod horse_harm;
mod horse_input;
pub mod horse_water;
pub mod horse_body;
pub mod horse_parts;
pub mod horse_save;
pub mod inventory;
pub mod modular;
pub mod modular_misc_port;
pub mod vehicle_push_port;
pub mod mount_points;
pub mod modular_inventory;
pub mod module_storage;
pub mod hop;
pub mod horse_move;
pub mod human;
pub mod input;
pub mod kayak;
pub mod legs;
pub mod math;
pub mod player_boat;
pub mod module_engine;
pub mod ram;
pub mod ride;
pub mod ride_misc_port;
pub mod rng;
pub mod seeker;
pub mod shore;
pub mod sub;
pub mod sub_drive;
pub mod snowmobile;
pub mod terrain;
pub mod train;
pub mod train_car;
pub mod train_set;
pub mod train_port;
pub mod complete_train_port;
pub mod complete_train;
pub mod crane;
pub mod crane_input;
pub mod crane_port;
pub mod magnet_port;
pub mod pid;
pub mod entity;
pub mod games;
pub mod ground;
pub mod ground_parts;
pub mod marine;
pub mod mlrs;
pub mod mountable;
pub mod mount_misc_port;
pub mod vehicle_module_port;
pub mod stats;
pub mod steering_port;
pub mod vector;
pub mod vehicle_base;
pub mod vehicle_children;
pub mod world;

use env::Env;

/// `BaseEntity.Flags` the families read.
pub mod flags {
    pub const ON: i32 = 0x2;
    pub const RESERVED1: i32 = 0x80;
    pub const RESERVED2: i32 = 0x100;
    pub const RESERVED3: i32 = 0x200;
    pub const RESERVED6: i32 = 0x4000;
    pub const RESERVED8: i32 = 0x1_0000;
    pub const RESERVED9: i32 = 0x2_0000;
    pub const RESERVED10: i32 = 0x4_0000;
    pub const RESERVED12: i32 = 0x20_0000;
    pub const RESERVED13: i32 = 0x40_0000;
    pub const RESERVED14: i32 = 0x400_0000;
    pub const RESERVED16: i32 = 0x1000_0000;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    ModularCar,
    Bike,
    Snowmobile,
    /// `PlayerHelicopter` (minicopter, scrap transport).
    Heli,
    /// `MotorRowboat` / `RHIB` / `HotAirBalloon`: no engine controller (`boat`).
    Rowboat,
    Rhib,
    Balloon,
    /// `BaseSubmarine` (solo, duo).
    Submarine,
    /// `TrainEngine` (workcart, locomotive).
    Train,
    /// `DiverPropulsionVehicle`.
    Dpv,
    /// `Kayak`: paddled, no fuel (`kayak`).
    Kayak,
    /// `RidableHorse` (`horse`).
    Horse,
    /// `BatteringRam` (`ram`).
    Ram,
    /// `MagnetCrane` (`crane_port`).
    Crane,
    /// `BaseSiegeWeapon`s without an engine that starts.
    Catapult,
    Ballista,
    SiegeTower,
}

impl Kind {
    pub fn is_siege(self) -> bool {
        matches!(self, Kind::Catapult | Kind::Ballista | Kind::SiegeTower)
    }

    /// Runs `VehicleEngineController` (the rest only own a fuel system).
    pub fn has_controller(self) -> bool {
        !matches!(self, Kind::Rowboat | Kind::Rhib | Kind::Balloon | Kind::Kayak | Kind::Horse)
    }
}

/// One engine-driven vehicle's server state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Vehicle {
    pub id: u64,
    pub kind: Kind,
    pub flags: i32,
    pub dead: bool,
    pub fuel: fuel::FuelSystem,
    pub engine: engine::EngineDef,
    pub car: car::Car,
    pub ride: ride::Ride,
    pub heli: heli::Heli,
    pub boat: boat::Boat,
    pub balloon: balloon::Balloon,
    pub sub: sub::Sub,
    pub train: train::Train,
    pub terrain: terrain::Terrain,
    pub kayak: kayak::Kayak,
    pub horse: horse::Horse,
    pub crane: crane_port::Crane,
    pub ground: mountable::GroundCollision,
}

/// The owner's `IEngineControllerUser.MeetsEngineRequirements`.
pub fn meets_engine_requirements(env: &mut dyn Env, v: &Vehicle) -> bool {
    match v.kind {
        Kind::ModularCar => car::meets_engine_requirements(env, v),
        Kind::Heli => heli::meets_engine_requirements(env, v),
        Kind::Submarine => sub::meets_engine_requirements(env, v),
        Kind::Dpv => dpv::meets_engine_requirements(env, v),
        Kind::Train => train::meets_engine_requirements(env, v),
        Kind::Ram => ram::meets_engine_requirements(env, v),
        Kind::Crane => crane_input::meets_engine_requirements(env, v),
        Kind::Catapult | Kind::Ballista | Kind::SiegeTower => false,
        _ => ride::meets_engine_requirements(env, v),
    }
}

/// The owner's `IEngineControllerUser.OnEngineStartFailed`.
pub fn on_engine_start_failed(env: &mut dyn Env, v: &Vehicle) {
    match v.kind {
        Kind::ModularCar => car::on_engine_start_failed(env, v),
        Kind::Heli => heli::on_engine_start_failed(env, v),
        Kind::Submarine => sub::on_engine_start_failed(env, v),
        Kind::Dpv => dpv::on_engine_start_failed(env, v),
        // MagnetCrane.OnEngineStartFailed and the siege weapons' are empty.
        Kind::Train | Kind::Crane | Kind::Catapult | Kind::Ballista | Kind::SiegeTower => {}
        Kind::Ram => ram::on_engine_start_failed(env, v),
        _ => ride::on_engine_start_failed(env, v),
    }
}

/// The owner's `OnFlagsChanged` past the engine's own (`v.flags` is `next`).
pub fn on_flags_changed(env: &mut dyn Env, v: &mut Vehicle, old: i32, next: i32) {
    match v.kind {
        Kind::ModularCar => car::on_flags_changed(env, v, old, next),
        Kind::Heli if v.heli.attack.is_some() => attack_heli::on_flags_changed(env, v, old),
        Kind::Heli => heli::on_flags_changed(env, v),
        Kind::Submarine => sub::on_flags_changed(env, v, old, next),
        Kind::Train => train::on_flags_changed(env, v, old, next),
        _ => {}
    }
}

/// `BaseVehicleSeat.LightToggle` → the vehicle's (`BasePlayer.LightToggle` while mounted).
pub fn light_toggle(env: &mut dyn Env, v: &mut Vehicle, player: u64) {
    match v.kind {
        Kind::Train => train::light_toggle(env, v, player),
        Kind::Submarine => sub::light_toggle(env, v, player),
        Kind::Dpv => dpv::light_toggle(env, v),
        Kind::Rowboat if v.boat.tug => boat::tug_light_toggle(env, v, player),
        Kind::Rhib => vehicle_base::rhib_light_toggle(env, v, player),
        Kind::Heli => vehicle_base::heli_light_toggle(env, v, player),
        // Ballista.LightToggle is empty.
        Kind::ModularCar | Kind::Bike | Kind::Snowmobile | Kind::Ram | Kind::Crane | Kind::Catapult | Kind::SiegeTower => vehicle_base::ground_light_toggle(env, v, player),
        _ => {}
    }
}

/// `GetMounted().PlayerServerInput(serverInput, player)` on the vehicle.
pub fn player_server_input(env: &mut dyn Env, v: &mut Vehicle, input: &input::InputState, player: u64) {
    match v.kind {
        Kind::ModularCar => car::player_server_input(env, v, input, player),
        Kind::Heli => heli::player_server_input(env, v, input, player),
        Kind::Rowboat | Kind::Rhib => boat::player_server_input(env, v, input, player),
        Kind::Balloon | Kind::Catapult | Kind::Ballista | Kind::SiegeTower => {}
        Kind::Kayak => kayak::player_server_input(env, v, input, player),
        Kind::Horse => horse::player_server_input(env, v, input, player),
        Kind::Submarine => sub::player_server_input(env, v, input, player),
        Kind::Dpv => dpv::player_server_input(env, v, input, player),
        Kind::Train => train::player_server_input(env, v, input, player),
        Kind::Ram => ram::player_server_input(env, v, input, player),
        Kind::Crane => crane_input::player_server_input(env, v, input, player),
        _ => ride::player_server_input(env, v, input, player),
    }
}
