//! Scheduled events (docs/server/EVENTS.md): the world's `EventSchedule`s (`schedule`) and the
//! airdrop — `CargoPlane` (`cargo_plane`), its `SupplyDrop` (`supply_drop`) and the
//! `SupplySignal` that calls one (`supply_signal`); the patrol heli (`heli`), the cargo ship
//! (`cargo`), the CH47 (`ch47`), the road Bradley (`bradley`), the F15 flyby (`f15`), the egg
//! and candy hunts (`hunt`), the travelling vendor's event gate (`vendor`), the excavator / deep
//! sea signal computer (`excavator_signal`).

pub mod bradley;
pub mod cargo;
pub mod cargo_plane;
pub mod ch47;
pub mod data;
pub mod dump;
pub mod turret_dump;
pub mod excavator_signal;
pub mod f15;
pub mod fall;
pub mod hunt;
pub mod lockstep;
pub mod map_marker_port;
pub mod convars_port;
pub mod misc_port;
pub mod halloween_dungeon_port;
pub mod dungeon_destroy;
pub mod portal;
pub mod portal_use;
pub mod seasonal_port;
pub mod schedule;
pub mod vendor;
pub mod smoke_grenade;
pub mod supply_drop;
pub mod supply_signal;
pub mod heli;

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::math::Vec3;
use crate::truth::Prefabs;

/// The event targets a schedule spawns (the rest are not ported).
pub const PORTED: [&str; 6] = ["CargoPlane", "PatrolHelicopter", "CargoShip", "CH47HelicopterAIController", "F15", "EggHuntEvent"];

/// Entity types whose raw prefab fields truth keeps for this module and others (`PrefabInfo::io`).
pub const RAW_FIELD_TYPES: [&str; 41] = [
    "VineMountable",
    "VineSwingingTree",
    "VineSwingingTreeStump",
    "Chicken",
    "SimpleShark",
    "DiveSiteBuoy",
    "MonumentBlocker",
    "SiegeTower",
    "MountedWeaponSeat",
    "EasterBasket",
    "TorchDeployableLightSource",
    "HalloweenDungeon",
    "XmasDungeon",
    "Megaphone",
    "Pooltable",
    "DeepSeaIsland",
    "DeepSeaFloatingCity",
    "GhostShip",
    "ElevatorStatic",
    "MicrophoneStand",
    "FarmableAnimal",
    "ElevatorLift",
    "ElevatorLiftPlayer",
    "CH47ReinforcementListener",
    "EggHuntEvent",
    "HalloweenHunt",
    "CollectableEasterEgg",
    "CargoPlane",
    "SupplySignal",
    "PatrolHelicopter",
    "CH47HelicopterAIController",
    "BradleyAPC",
    "WaterWheelMountable",
    "CCTV_RC",
    "ComputerStation",
    "ApartmentTerminal",
    "DeployableSiegeExplosive",
    "Parachute",
    "MountedWeapon",
    "HotAirBalloon",
    "InstantCameraTool",
];

/// The module's delayed calls (`entity::invoke::Invoke::Event`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `SupplyDrop.MakeLootable`
    MakeLootable,
    /// `SupplyDrop.CheckNightLight` (repeating)
    CheckNightLight,
    /// `SupplySignal.FinishUp` / `SmokeGrenade.FinishUp` (each type's own)
    SignalFinishUp,
    SmokeFinishUp,
    /// `SmokeGrenade.CheckForWater` (repeating)
    CheckForWater,
    /// `PatrolHelicopterAI.DestroyMe`
    HeliDestroy,
    /// `PatrolHelicopter.ClearFlares`
    HeliClearFlares,
    Cargo(cargo::Timer),
    Ch47(ch47::Timer),
    Bradley(bradley::Timer),
    F15(f15::Timer),
    Hunt(hunt::Timer),
    /// `PuzzleReset.RespawnGroups` outside lockstep, on the reset's carrier.
    PuzzleRespawn,
    /// `ExcavatorSignalComputer.ChargeThink` outside lockstep (repeating)
    ChargeThink,
    /// `ExcavatorSignalComputer.StopTransmitting`
    StopTransmitting,
}

/// Startup: truth events.json's schedules (none without the file).
pub fn install(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("events.json");
    let data = match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| data::EventData::from_json(&t)) {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!("events: {}: {e}", path.display());
            data::EventData::default()
        }
    };
    schedule::install(world, &data);
    world.insert_resource(data);
}

/// The event entities' truth data and convars (no draws): before the save's entities run
/// `ServerInit` (`lifecycle::init_restored`), which a restored cargo ship or heli reads.
pub fn load_data(world: &mut World) {
    heli::install(world);
    cargo::install(world);
    ch47::install(world);
    bradley::install(world);
}

/// `ServerInit` of the event entities, each entered only for its class (a `#[hit]` records on entry).
pub fn server_init(world: &mut World, e: Entity) {
    type Init = fn(&mut World, Entity);
    let inits: [(&str, Init); 10] = [
        ("CargoPlane", cargo_plane::server_init),
        ("SupplyDrop", supply_drop::server_init),
        ("PatrolHelicopter", heli::server_init),
        ("CargoShip", cargo::server_init),
        ("HarborCraneContainerPickup", cargo::crane::server_init),
        ("CargoShipContainer", cargo::crane::container::server_init),
        ("CH47HelicopterAIController", ch47::server_init),
        ("BradleyAPC", bradley::server_init),
        ("F15", f15::server_init),
        ("ExcavatorSignalComputer", excavator_signal::server_init),
    ];
    smoke_grenade::server_init(world, e);
    for (ty, init) in inits {
        if is(world, e, ty) {
            init(world, e);
        }
    }
    hunt::server_init(world, e);
}

/// `TriggeredEventSpawn` (the `TriggeredEventPrefab`'s message before `Spawn`).
pub fn triggered_event_spawn(world: &mut World, e: Entity) {
    cargo::triggered_event_spawn(world, e);
    ch47::triggered_event_spawn(world, e);
}

/// Each frame before `Update` (Unity's `FixedUpdate`): the falling crates, the heli's impact
/// check, the cargo ship, the CH47s, the Bradleys.
pub fn fixed_update(world: &mut World) {
    fall::fixed_update(world);
    heli::fixed_update(world);
    cargo::fixed_update(world);
    ch47::fixed_update(world);
    bradley::fixed_update(world);
    f15::fixed_update(world);
}

/// Each frame (Unity `Update`, after `ServerMgr.Update`): the schedules, the planes, the hunts.
pub fn frame(world: &mut World) {
    schedule::frame(world);
    cargo_plane::update(world);
    heli::update(world);
    hunt::update(world);
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::MakeLootable => supply_drop::make_lootable(world, e),
        Timer::CheckNightLight => supply_drop::check_night_light(world, e),
        Timer::SignalFinishUp => crate::entity::kill::kill(world, e),
        Timer::SmokeFinishUp => smoke_grenade::finish_up(world, e),
        Timer::CheckForWater => smoke_grenade::check_for_water(world, e),
        Timer::HeliDestroy => heli::destroy_me(world, e),
        Timer::HeliClearFlares => heli::clear_flares(world, e),
        Timer::Cargo(t) => cargo::run_timer(world, e, t),
        Timer::Ch47(t) => ch47::run_timer(world, e, t),
        Timer::Bradley(t) => bradley::run_timer(world, e, t),
        Timer::F15(t) => f15::run_timer(world, e, t),
        Timer::Hunt(t) => hunt::run_timer(world, e, t),
        Timer::PuzzleRespawn => crate::spawn_group::respawn_carried(world, e),
        Timer::ChargeThink => excavator_signal::charge_think_timer(world, e),
        Timer::StopTransmitting => excavator_signal::stop_transmitting(world, e),
    }
}

/// `GameManager.CreateEntity(path, pos)` + `Spawn` with a type's state set in between by
/// `before_spawn` (`SendMessage("InitDropPosition")`, `globalBroadcast`).
pub fn spawn_with(world: &mut World, path: &str, pos: Vec3, before_spawn: impl FnOnce(&mut World, Entity)) -> Option<Entity> {
    let prefab = world.resource::<Prefabs>().id_of(path)?;
    let e = crate::entity::spawn::create_prefab(world, prefab, pos, Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0))?;
    before_spawn(world, e);
    crate::lifecycle::server_init(world, e);
    crate::children::spawn_with_first_update(world, e, |w| {
        crate::entity::network::send_network_update_immediate(w, e);
        crate::lifecycle::spawned(w, e);
    });
    Some(e)
}

pub fn spawn(world: &mut World, path: &str, pos: Vec3) -> Option<Entity> {
    spawn_with(world, path, pos, |_, _| {})
}

/// The prefab's raw serialized fields (truth `PrefabInfo::io`).
pub(crate) fn raw_field(world: &World, e: Entity, name: &str) -> Option<serde_json::Value> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.io.as_ref()?.get(name).cloned()
}

fn is(world: &World, e: Entity, ty: &str) -> bool {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is(ty))
}
