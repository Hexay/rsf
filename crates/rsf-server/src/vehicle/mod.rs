//! Vehicles and siege weapons (`BaseVehicle`, `BaseMountable`) without rigidbody physics: the
//! `UpdateClients` RPCs on their cadence, seats, and a replay's collisions (docs/server/VEHICLES.md).

pub mod antihack_velocity;
pub mod attached_modules;
pub mod ballista;
pub mod balloon_equip;
pub mod balloon_ground;
pub mod base_vehicle;
pub mod boat_load;
pub mod car_body_detach;
pub mod car_body_live;
#[cfg(feature = "physx")]
pub mod bike_px;
#[cfg(feature = "physx")]
mod car_com;
#[cfg(feature = "physx")]
pub mod car_px;
#[cfg(feature = "physx")]
pub mod ram_px;
#[cfg(feature = "physx")]
pub mod snowmobile_px;
mod sub_loot;
#[cfg(feature = "physx")]
pub mod horse_px;
mod ride_server_init;
mod embedded;
#[cfg(feature = "physx")]
mod car_px_env;
#[cfg(feature = "physx")]
mod car_px_watch;
#[cfg(feature = "physx")]
mod car_stuck;
mod camper_fields;
pub mod camper_loot;
mod car_body_vector;
pub mod car_live;
pub mod car_sync;
pub mod car_damage;
mod car_damage_vector;
pub mod vehicle_hurt;
pub(crate) mod car_pose_vector;
pub mod catapult;
pub mod climb;
pub mod clipping;
pub mod collision_damage;
pub mod comfort;
pub mod conditionals;
#[cfg(feature = "physx")]
pub mod crane_body;
pub mod crane_colliders;
pub mod crane_params;
pub mod crane_unsimulated;
pub mod crane_vector;
pub(crate) mod crude_explosion;
pub mod death;
pub mod decay;
pub mod dismount;
pub mod dismount_pos;
mod dismount_seat;
pub mod dpv;
pub mod engine;
pub mod fire_projectile;
pub mod force_mount;
pub mod gear_protection;
pub mod heli_damage;
#[cfg(feature = "physx")]
pub mod heli_px;
pub mod horse_claim;
pub mod horse_food;
pub mod horse_hitch;
pub mod horse_inventory;
pub mod horse_lead;
#[cfg(feature = "physx")]
pub mod horse_tow;
pub mod horse_meal;
mod horse_mount;
pub mod hurt;
pub mod hurt_contents;
pub mod hurt_ex;
mod hurt_ex_fields;
pub mod hurt_ex_tick;
pub mod trigger_mount;
mod hurt_pins;
pub mod ground_damage;
pub mod hurt_tick;
mod hurt_volume;
pub mod keycode;
pub mod loot;
pub mod mlrs;
pub mod modular_car;
pub mod modular_load;
pub mod modular_preset;
pub mod mount;
pub mod mountable_port;
mod mount_anchor;
mod mount_checks;
mod mount_sync;
mod module_use;
mod mounted_aim;
pub mod mounted_weapon;
pub mod npc_mount;
pub mod parachute;
pub mod parachute_body;
pub mod parachute_deploy;
pub mod parachute_end;
pub mod parachute_flight;
pub mod parachute_step;
pub mod pins;
pub mod player_boat;
pub mod player_boat_aboard;
pub mod player_boat_damage;
pub mod player_boat_deploy;
pub mod player_boat_edit;
pub mod player_boat_anchored;
pub mod player_boat_steering;
pub mod pool_vehicle;
pub mod push;
pub mod push_action;
pub mod ragdoll;
mod push_rules;
mod push_shadow;
pub mod push_trigger;
mod push_trigger_volume;
pub mod ram_attack;
pub mod ram_door;
mod seats;
pub mod shore_drift;
pub mod siege;
pub mod siege_explosive;
pub mod siege_raise;
pub mod siege_tower;
pub mod spawner;
pub mod sliding_windows;
pub mod snowmobile;
pub mod spawned;
pub mod switched_colliders;
mod taxi;
pub mod track;
pub mod track_pins;
pub mod track_sends;
pub mod track_step;
pub mod unseen_moves;
mod velocity_vector;
pub mod update;
pub mod vine;
pub mod zipline;
pub mod waterwheel;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use crate::entity::{Networkable, net_cached::with_query, rpc_server::RpcError, save::SaveInfo};
use crate::rand::UnityRandom;
use crate::truth::{PrefabInfo, Prefabs};

pub use self::{base_vehicle::get_driver as driver, mount::Mounted, seats::{from_mounted, has_driver, is_driver_seat, seats_of, swap}};

/// Which `UpdateClients` a vehicle sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    BatteringRam,
    Bike { sidecar: bool, sprint: bool },
    Snowmobile,
    Submarine,
    ModularCar,
    /// `PlayerHelicopter.UpdateNetwork`: no RPC, a network update while driven.
    PlayerHelicopter,
    /// `RidableHorse.UpdateClients` (`CLIENT_HorseUpdate`) while ridden.
    Horse,
    /// `TrainCar.UpdateClients` (`BaseTrainUpdate`) while not stationary.
    Train,
    /// No client update of its own (yet).
    Other,
}

impl Kind {
    fn of(info: &PrefabInfo) -> Self {
        let v = info.fields.vehicle.as_ref();
        if info.is("BatteringRam") {
            Self::BatteringRam
        } else if info.is("Bike") {
            Self::Bike { sidecar: v.is_some_and(|v| v.has_sidecar), sprint: v.is_some_and(|v| v.can_sprint) }
        } else if info.is("Snowmobile") {
            Self::Snowmobile
        } else if info.is("BaseSubmarine") {
            Self::Submarine
        } else if info.is("ModularCar") {
            Self::ModularCar
        } else if info.is("PlayerHelicopter") {
            Self::PlayerHelicopter
        } else if info.is("RidableHorse") {
            Self::Horse
        } else if info.is("TrainCar") {
            Self::Train
        } else {
            Self::Other
        }
    }

    /// `ServerInit`'s `InvokeRandomized(method, 0, repeat, random)`.
    fn cadence(self) -> Option<(&'static str, f32, f32)> {
        match self {
            Self::BatteringRam => Some(("BatteringRam.UpdateClients", 0.1, 0.01)),
            Self::Bike { .. } => Some(("Bike.UpdateClients", 0.1, 0.01)),
            Self::Snowmobile => Some(("Snowmobile.UpdateClients", 0.15, 0.02)),
            Self::Submarine => Some((update::SUB_UPDATE, 0.15, 0.02)),
            Self::ModularCar => Some(("ModularCar.UpdateClients", 0.15, 0.02)),
            Self::PlayerHelicopter => Some((update::HELI_UPDATE, 0.2, 0.05)),
            Self::Horse => Some((engine::horse::UPDATE, 0.333, 0.1)),
            Self::Train => Some((engine::train_car::UPDATE_CLIENTS, 0.15, 0.02)),
            Self::Other => None,
        }
    }
}

/// A vehicle's runtime state.
#[derive(Component, Debug, Clone)]
pub struct Vehicle {
    pub kind: Kind,
    /// When `UpdateClients` runs next (sim seconds).
    next_update: f32,
    /// The invoke's `Random.Range` jitter. Gotcha: vanilla draws it from the global stream; a
    /// vehicle-local generator keeps it from shifting every other unpinned draw.
    jitter: UnityRandom,
    /// Run by lockstep's invoke list instead (`update::heli_server_init`).
    lockstep: bool,
    /// Its `TriggerSafeZone` contacts (`world::safe_zone_trigger`).
    pub safe_zones: crate::world::safe_zone_trigger::Contacts,
    /// A boat's `lastDriftCheckStatus` once a check set one (`shore_drift`); kept here so the
    /// first check inserts no component (an archetype move reorders queries).
    pub drift_status: Option<String>,
    /// A boat's `shoreDriftTimer` as the invoke clock's time it read 0 (`shore_drift`), here for the same reason.
    pub shore_drift_zero: f32,
    /// A `PlayerBoat`'s `timeSinceLastUsed`, likewise, once ours reset it; None: its loaded record's (`player_boat`).
    pub last_used_zero: Option<f32>,
    /// `PlayerBoat.boatSpawnTime` of a boat finished here, and its `KilledForEditMode` (`player_boat_edit`).
    pub boat_spawn_time: Option<f32>,
    pub killed_for_edit_mode: bool,
    /// `SteeringWheels.Cached` of a boat killed for edit mode: its `OnChildRemoved` no longer uncaches the orphaned.
    pub edit_wheels: Vec<Entity>,
    /// `PlayerBoat.parentingTriggers` (`parent::boat_triggers`) and `steering` (`player_boat_steering`).
    pub block_triggers: Vec<crate::truth::parent_triggers::ParentTrigger>,
    pub boat_steering: f32,
    /// `PlayerBoat.Anchored` and `BaseBoat.driftDelayedUntil` (`player_boat_anchored`).
    pub boat_anchored: bool,
    pub drift_delayed_until: f32,
    /// A `VehicleModuleStorage`'s `lastExplosionSpawned`: the Time.time it was zeroed at
    /// (`crude_explosion`), here for the same reason.
    pub last_explosion_spawned: f32,
    /// A magnet crane's Fixed-mode Animator steps since spawn (`crane_colliders`), here for the same reason.
    pub animator_steps: u32,
    /// The local rotation that Animator last wrote its own GameObject (`crane_body`); `None`: the prefab's.
    pub animator_node: Option<rsf_physics::Quat>,
    /// A train engine's `EngineDamageOverTime.recentDamage` (time, amount), here for the same reason.
    pub engine_damage: Vec<(f32, f32)>,
    /// A loaded boat's `BuoyancyPoint.randomOffset`s, drawn before its body exists (`physx::boat::server_init`).
    pub buoyancy_offsets: Vec<f32>,
    /// A train car's decay timer, here for the same reason.
    pub train_decay: engine::train_decay::TrainDecay,
    /// A horse's leader, here for the same reason.
    pub lead: horse_lead::HorseLead,
    /// A horse's trough and meals, here for the same reason.
    pub hitch: horse_hitch::HorseHitch,
    /// What a horse tows, here for the same reason.
    #[cfg(feature = "physx")]
    pub tow: horse_tow::HorseTow,
}

/// Types the runtime networks but whose movement is not simulated or pinned (AI-driven).
fn excluded(info: &PrefabInfo) -> bool {
    info.is("RidableHorse")
}

/// Whether the save's records of this type are restored (`entity::saved`).
pub fn restorable(info: &PrefabInfo) -> bool {
    info.is("BaseVehicle") && !excluded(info)
}

/// port: BaseVehicle.ServerInit — the `UpdateClients` invoke of the types that have one.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(net) = world.get::<Networkable>(e).cloned() else { return };
    let spawn_origin = crate::entity::bounds::position(world, e).unwrap_or_default();
    engine::train_signal::server_init(world, e);
    horse_inventory::server_init(world, e);
    mounted_weapon::server_init(world, e);
    modular_car::server_init(world, e);
    siege_raise::server_init(world, e);
    sliding_windows::server_init(world, e);
    engine::server_init(world, e);
    parachute::server_init(world, e);
    engine::turret::server_init(world, e);
    engine::rockets::server_init(world, e);
    crane_params::server_init(world, e);
    let Some(info) = world.resource::<Prefabs>().get(net.prefab_id) else { return };
    let rowboat = info.is("MotorRowboat");
    let boat = info.is("BaseBoat");
    let balloon = info.is("HotAirBalloon");
    #[cfg(feature = "physx")]
    let dives = info.is("BaseSubmarine") || info.is("DiverPropulsionVehicle");
    if info.is("BaseVehicle") {
        let kind = Kind::of(info);
        let now = crate::determinism::start::time(world);
        let jitter = UnityRandom::init_state(net.id.0 as i32);
        let train_decay = engine::train_decay::TrainDecay { decaying_for: 0.0, last_tick: now, spawn_origin };
        let saved = kind.cadence().and_then(|(method, ..)| crate::entity::invoke_lockstep::saved_delay(world, e, method));
        #[cfg(feature = "physx")]
        let tow = horse_tow::HorseTow::saved(world, e);
        // `train_car::server_init` queued its invoke
        let lockstep = kind == Kind::Train && world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>();
        world.entity_mut(e).insert(Vehicle { kind, next_update: now + saved.unwrap_or(0.0), jitter, lockstep, safe_zones: Default::default(), drift_status: None, shore_drift_zero: 0.0, last_used_zero: None, boat_spawn_time: None, killed_for_edit_mode: false, edit_wheels: Vec::new(), block_triggers: Vec::new(), boat_steering: 0.0, boat_anchored: false, drift_delayed_until: 0.0, last_explosion_spawned: 0.0, animator_steps: 0, animator_node: None, engine_damage: Vec::new(), buoyancy_offsets: Vec::new(), train_decay, lead: Default::default(), hitch: Default::default(), #[cfg(feature = "physx")] tow });
        crate::npc::navbuild::settle::vehicle_server_init(world, e);
        if matches!(kind, Kind::Bike { .. }) {
            decay::schedule_decay(world, e, decay::BIKE, "Bike.ServerInit");
        }
        if kind == Kind::PlayerHelicopter {
            update::heli_server_init(world, e);
        }
        if kind == Kind::Submarine {
            update::sub_server_init(world, e);
        }
        if kind == Kind::Horse {
            engine::horse::server_init(world, e);
        }
    }
    if boat {
        shore_drift::server_init(world, e);
        player_boat::server_init(world, e);
    }
    if rowboat {
        engine::boat_decay::server_init(world, e);
    }
    ballista::server_init(world, e);
    if balloon {
        decay::schedule_decay(world, e, decay::BALLOON, "HotAirBalloon.ServerInit");
    }
    balloon_ground::server_init(world, e);
    mlrs::server_init(world, e);
    catapult::server_init(world, e);
    vine::server_init(world, e);
    // Any rigid body, not only vehicles (hackable crates settle too).
    track::claim_fresh(world, e);
    #[cfg(feature = "physx")]
    if boat || dives || balloon {
        crate::item_physics::physx::boat::server_init(world, e);
    }
}

/// Per frame (Inbound): due `UpdateClients` invokes (a replay's pinned runs in place of a pinned
/// vehicle's schedule: `track::UpdatePins`) in net id order, then the replay's pinned collisions.
pub fn frame(world: &mut World) {
    let now = crate::determinism::start::time(world);
    let mut due: Vec<(u64, Entity, Option<usize>)> =
        with_query::<(Entity, &Networkable, &Vehicle), Without<track::UpdatePins>, _>(world, |q, world| {
            q.iter(world)
                .filter(|(_, _, v)| v.next_update <= now && !v.lockstep && v.kind.cadence().is_some())
                .map(|(e, n, _)| (n.id.0, e, None))
                .collect()
        });
    for (e, runs) in track::due_updates(world) {
        if let Some(n) = world.get::<Networkable>(e).filter(|_| runs > 0) {
            due.push((n.id.0, e, Some(runs)));
        }
    }
    due.sort_unstable();
    for (_, e, pinned) in due {
        for _ in 0..pinned.unwrap_or(1) {
            update::update_clients(world, e);
        }
        if pinned.is_none() {
            reschedule(world, e, now);
        }
    }
    engine::turret::poll(world);
    engine::rockets::poll(world);
    track::frame(world);
    track_pins::apply_stationary(world);
    ragdoll::frame(world);
    mount::sync(world);
    siege::frame(world);
    catapult::frame(world);
    ballista::frame(world);
    death::frame(world);
    pins::frame(world);
}

/// `InvokeHandlerBase`'s repeat: the next run keeps the period's phase, plus the jitter (a replay's recorded draw).
fn reschedule(world: &mut World, e: Entity, now: f32) {
    let Some((kind, id)) = world.get::<Vehicle>(e).map(|v| v.kind).zip(world.get::<Networkable>(e).map(|n| n.id.0)) else { return };
    let Some((method, repeat, random)) = kind.cadence() else { return };
    let recorded = crate::rand::jitter::pinned(world, method, id, random);
    let Some(mut v) = world.get_mut::<Vehicle>(e) else { return };
    let jitter = recorded.unwrap_or_else(|| v.jitter.range(-random, random));
    v.next_update = crate::entity::invoke_tick::reschedule(now, v.next_update, repeat) + jitter;
}

/// Client RPCs on vehicles and mountables; `false` when none takes it.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if camper_loot::on_rpc(world, player, target, msg.name_id)
        || engine::wagon_loot::on_rpc(world, player, target, msg)?
        || loot::on_rpc(world, player, target, msg.name_id)
        || keycode::on_rpc(world, player, target, msg)?
        || push::on_rpc(world, player, target, msg.name_id)
        || taxi::on_rpc(world, player, target, msg)?
        || siege::on_rpc(world, player, target, msg.name_id)
        || catapult::on_rpc(world, player, target, msg.name_id)
        || ballista::rpc::on_rpc(world, player, target, msg)?
        || vine::on_rpc(world, player, target, msg)?
        || zipline::on_rpc(world, player, target, msg)
        || engine::on_rpc(world, player, target, msg)?
        || engine::attack::on_rpc(world, player, target, msg)
        || engine::train_couple::on_rpc(world, player, target, msg)?
        || engine::rhib_release::on_rpc(world, player, target, msg.name_id)
        || balloon_equip::on_rpc(world, player, target, msg)?
        || mlrs::rpc::on_rpc(world, player, target, msg)?
        || module_use::on_rpc(world, player, target, msg)?
        || mounted_aim::on_rpc(world, player, target, msg)?
        || siege_raise::on_rpc(world, player, target, msg)?
    {
        return Ok(true);
    }
    mount::on_rpc(world, player, target, msg.name_id)
}

/// The vehicle and mountable parts of `Save`: who is mounted where, a gun's aim.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut rsf_proto::generated::protobuf::Entity) {
    mount::save(world, e, info, msg);
    spawned::save(world, e, info, msg);
    horse_inventory::save(world, e, info, msg);
    ballista::save(world, e, msg);
    mlrs::save::save(world, e, msg);
    vine::save(world, e, info, msg);
    zipline::ride::save(world, e, msg);
    engine::save(world, e, msg);
    engine::ground_save::save(world, e, info, msg);
    boat_load::save(world, e, msg);
    balloon_equip::save(world, e, msg);
    crane_params::save(world, e, info, msg);
    ragdoll::save(world, e, info, msg);
}

/// port: BasePlayer.OnReceiveTick's `GetMounted().PlayerServerInput(serverInput, this)` — each override.
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity) {
    let Some(seat) = world.get::<Mounted>(player).map(|m| m.seat) else { return };
    ballista::player_server_input(world, player, seat);
    engine::player_server_input(world, player, seat);
    mlrs::player_server_input(world, player, seat);
    waterwheel::player_server_input(world, player, seat);
    parachute::player_server_input(world, player, seat);
    vine::ride::player_server_input(world, player, seat);
    zipline::ride::player_server_input(world, player, seat);
    crate::deployable::electric::computer::player_server_input(world, player, seat);
}

/// port: BasePlayer.ScaleDamage's `GetMounted().ScaleDamageForPlayer(this, info)`.
#[crate::probe::hit]
pub fn scale_damage_for_player(world: &World, player: Entity, info: &mut crate::combat::hit::HitInfo) {
    let Some(seat) = world.get::<Mounted>(player).map(|m| m.seat) else { return };
    gear_protection::scale_rider_damage(world, seat, info);
    ballista::damage::scale_damage_for_player(world, seat, info);
}

pub use crate::entity::bounds::parent_entity as parent_of;

fn prefab(world: &World, e: Entity) -> Option<&PrefabInfo> {
    world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)
}

/// The vehicle a mountable belongs to (`VehicleParent`; a vehicle is its own).
pub fn vehicle_of(world: &World, e: Entity) -> Option<Entity> {
    if world.get::<Vehicle>(e).is_some() {
        return Some(e);
    }
    let p = parent_of(world, e)?;
    world.get::<Vehicle>(p).is_some().then_some(p)
}
