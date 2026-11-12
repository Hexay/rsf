//! Vehicles and siege weapons (`BaseVehicle`, `BaseMountable`): what runs without rigidbody
//! physics — the per-vehicle `UpdateClients` RPCs on their invoke cadence, mounting and
//! dismounting seats, and, in a replay, the collisions vanilla's physics produced. Boundary and
//! status: docs/server/VEHICLES.md.

pub mod ballista;
pub mod boat_load;
pub mod car_damage;
pub mod climb;
pub mod clipping;
pub mod death;
pub mod dismount;
pub mod dismount_pos;
pub mod dpv;
pub mod engine;
pub mod fire_projectile;
pub mod heli_damage;
pub mod horse_inventory;
pub mod hurt;
mod hurt_contents;
pub mod keycode;
pub mod loot;
pub mod modular_car;
pub mod modular_load;
pub mod mount;
pub mod mounted_weapon;
pub mod npc_mount;
pub mod pins;
pub mod push;
pub mod siege;
pub mod siege_tower;
pub mod snowmobile;
pub mod spawned;
pub mod track;
pub mod update;
pub mod vine;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use crate::entity::net_cached::{net_cached, with_query};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::Networkable;
use crate::rand::UnityRandom;
use crate::sim::SimTime;
use crate::truth::{PrefabInfo, Prefabs};

pub use mount::Mounted;

/// Which `UpdateClients` a vehicle sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    BatteringRam,
    Bike { sidecar: bool, sprint: bool },
    Snowmobile,
    Submarine,
    ModularCar,
    DiverPropulsion,
    /// `PlayerHelicopter.UpdateNetwork`: no RPC, a network update while driven.
    PlayerHelicopter,
    /// `RidableHorse.UpdateClients` (`CLIENT_HorseUpdate`) while ridden.
    Horse,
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
        } else if info.is("DiverPropulsionVehicle") {
            Self::DiverPropulsion
        } else if info.is("PlayerHelicopter") {
            Self::PlayerHelicopter
        } else if info.is("RidableHorse") {
            Self::Horse
        } else {
            Self::Other
        }
    }

    /// `ServerInit`'s `InvokeRandomized(UpdateClients, 0, repeat, random)`.
    fn cadence(self) -> Option<(f32, f32)> {
        match self {
            Self::BatteringRam | Self::Bike { .. } => Some((0.1, 0.01)),
            Self::Snowmobile | Self::Submarine | Self::ModularCar | Self::DiverPropulsion => Some((0.15, 0.02)),
            Self::PlayerHelicopter => Some((0.2, 0.05)),
            Self::Horse => Some((0.333, 0.1)),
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
    horse_inventory::server_init(world, e);
    mounted_weapon::server_init(world, e);
    modular_car::server_init(world, e);
    engine::server_init(world, e);
    let Some(info) = world.resource::<Prefabs>().get(net.prefab_id) else { return };
    let rowboat = info.is("MotorRowboat");
    if info.is("BaseVehicle") {
        let kind = Kind::of(info);
        let now = world.resource::<SimTime>().seconds();
        let jitter = UnityRandom::init_state(net.id.0 as i32);
        world.entity_mut(e).insert(Vehicle { kind, next_update: now, jitter });
    }
    if rowboat {
        // port: MotorRowboat.ServerInit's InvokeRandomized(BoatDecay, Random.Range(30, 60), …): the draw
        crate::rand::unpinned_range(world, "MotorRowboat.ServerInit", 30.0, 60.0);
    }
    ballista::server_init(world, e);
    vine::server_init(world, e);
    // Any rigid body, not only vehicles (hackable crates settle too).
    track::claim_fresh(world, e);
}

/// Per frame (Inbound): due `UpdateClients` invokes (a replay's pinned runs in place of a pinned
/// vehicle's schedule: `track::UpdatePins`) in net id order, then the replay's pinned collisions.
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity, Option<usize>)> =
        with_query::<(Entity, &Networkable, &Vehicle), Without<track::UpdatePins>, _>(world, |q, world| {
            q.iter(world)
                .filter(|(_, _, v)| v.next_update <= now && v.kind.cadence().is_some())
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
    track::frame(world);
    vine::frame(world);
    mount::sync(world);
    siege::frame(world);
    ballista::frame(world);
    hurt::frame(world);
    death::frame(world);
    pins::frame(world);
}

/// `InvokeHandlerBase`'s repeat: the next run keeps the period's phase, plus the jitter.
fn reschedule(world: &mut World, e: Entity, now: f32) {
    let Some(mut v) = world.get_mut::<Vehicle>(e) else { return };
    let Some((repeat, random)) = v.kind.cadence() else { return };
    let late = now - v.next_update;
    let jitter = v.jitter.range(-random, random);
    v.next_update = now + repeat - late % repeat + jitter;
}

/// Client RPCs on vehicles and mountables; `false` when none takes it.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if loot::on_rpc(world, player, target, msg.name_id)
        || keycode::on_rpc(world, player, target, msg)?
        || push::on_rpc(world, player, target, msg.name_id)
        || siege::on_rpc(world, player, target, msg.name_id)
        || ballista::rpc::on_rpc(world, player, target, msg)?
        || vine::on_rpc(world, player, target, msg)?
        || engine::on_rpc(world, player, target, msg)?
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
    vine::save(world, e, msg);
    engine::storage::save(world, e, msg);
}

/// port: BasePlayer.OnReceiveTick's `GetMounted().PlayerServerInput(serverInput, this)` — a gun
/// aims; a ported family's driver drives (`engine`).
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity) {
    let Some(seat) = world.get::<Mounted>(player).map(|m| m.seat) else { return };
    ballista::player_server_input(world, player, seat);
    engine::player_server_input(world, player, seat);
}

/// port: BasePlayer.ScaleDamage's `GetMounted().ScaleDamageForPlayer(this, info)` — only the siege
/// guns' override is ported (`ballista::damage`); the vehicles' own (`IsSafe`, …) are not.
#[crate::probe::hit]
pub fn scale_damage_for_player(world: &World, player: Entity, info: &mut crate::combat::hit::HitInfo) {
    let Some(seat) = world.get::<Mounted>(player).map(|m| m.seat) else { return };
    ballista::damage::scale_damage_for_player(world, seat, info);
}

/// port: BaseEntity.RPC_Server.FromMounted — the target is a mountable the player sits on (its
/// own rider: a vehicle with child seats has none, the Ballista's is its driver), or the target's
/// parent is.
#[crate::probe::hit]
pub fn from_mounted(world: &mut World, target: Entity, player: Entity) -> bool {
    let mountable = |world: &World, e: Entity| prefab(world, e).is_some_and(|i| i.is("BaseMountable"));
    let seat = if mountable(world, target) { Some(target) } else { parent_of(world, target).filter(|&p| mountable(world, p)) };
    let Some(seat) = seat else { return false };
    if prefab(world, seat).is_some_and(|i| i.is("Ballista")) {
        return loot::driver_of(world, seat) == Some(player);
    }
    mount::mounted_on(world, seat) == Some(player)
}

/// The entity's parent (`entity::bounds::parent_entity`).
pub fn parent_of(world: &World, e: Entity) -> Option<Entity> {
    crate::entity::bounds::parent_entity(world, e)
}

fn prefab(world: &World, e: Entity) -> Option<&PrefabInfo> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(id)
}

/// The vehicle a mountable belongs to (`VehicleParent`; a vehicle is its own).
pub fn vehicle_of(world: &World, e: Entity) -> Option<Entity> {
    if world.get::<Vehicle>(e).is_some() {
        return Some(e);
    }
    let p = parent_of(world, e)?;
    world.get::<Vehicle>(p).is_some().then_some(p)
}

/// The vehicle's mount points (its seats), in net id order.
pub fn seats_of(world: &mut World, vehicle: Entity) -> Vec<Entity> {
    let mountables = net_cached(world, (), |world| {
        let mut v: Vec<(u64, Entity)> = world
            .query::<(Entity, &Networkable)>()
            .iter(world)
            .filter(|&(e, _)| prefab(world, e).is_some_and(|i| i.is("BaseMountable")))
            .map(|(e, n)| (n.id.0, e))
            .collect();
        v.sort_unstable();
        Mountables(v)
    });
    with_query::<crate::children::ParentParts, (), _>(world, |q, world| {
        let (q, index) = (q.query(world), world.get_resource::<crate::entity::NetIndex>());
        let parent = |e: Entity| q.get(e).ok().and_then(|p| crate::children::parent_from(index, p)).filter(|&p| p != e);
        mountables.0.iter().filter(|&&(_, e)| parent(e) == Some(vehicle)).map(|&(_, e)| e).collect()
    })
}

/// Every `BaseMountable` networkable, as (net id, entity) in order.
struct Mountables(Vec<(u64, Entity)>);

/// Whether `seat` is one of its vehicle's driver mount points (`MountPointInfo.isDriver`).
pub fn is_driver_seat(world: &World, vehicle: Entity, seat: Entity) -> bool {
    let (Some(v), Some(s)) = (prefab(world, vehicle), prefab(world, seat)) else {
        return false;
    };
    let path = s.path.to_lowercase();
    v.fields
        .vehicle
        .as_ref()
        .is_some_and(|f| f.mount_points.iter().any(|m| m.is_driver && m.prefab == path))
}

/// port: BaseVehicle.HasDriver — a player mounted on a driver seat.
#[crate::probe::hit]
pub fn has_driver(world: &mut World, vehicle: Entity) -> bool {
    let seats = seats_of(world, vehicle);
    seats.into_iter().any(|s| mount::mounted_on(world, s).is_some() && is_driver_seat(world, vehicle, s))
}
