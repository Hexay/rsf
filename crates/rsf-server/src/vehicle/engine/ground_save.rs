//! `Save` of the ground and water vehicles: the message starts as the record a loaded one has. What the rigid
//! body moves (`driveWheelVel`, a steer angle, `sidecarAngle`, the ram's door) stays the record's, else at rest.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_vehicle::car::SeatInputs;
use rsf_vehicle::{Vehicle as Model, ride};

use super::Engine;
use super::fuel_env::fuel_item;
use crate::base::flags;
use crate::deployable::ctx::is;
use crate::entity::msg_pool::pooled_car_code;
use crate::entity::save::SaveInfo;
use crate::entity::{NetId, NetIndex};
use crate::math::mathf::round_to_int;
use crate::vehicle::loot::storage_id;
use crate::vehicle::update::RAM_DOOR_CLOSED;
use crate::vehicle::{Kind, Vehicle};

/// `DriveWheelVelocity` and `DoorAngle`: the PhysX scene's once it has moved the door, else a restored ram's saved
/// ones (a sleeping body's wheels and hinge hold them until it wakes), else a fresh ram at rest.
pub fn ram_wheel_and_door(world: &World, e: Entity) -> (f32, f32) {
    #[cfg(feature = "physx")]
    if let Some(live) = crate::vehicle::ram_px::wheel_and_door(world, e) {
        return live;
    }
    world
        .get::<crate::entity::saved::Restored>(e)
        .and_then(|r| r.0.battering_ram.as_deref())
        .map_or((0.0, RAM_DOOR_CLOSED), |r| (r.drive_wheel_vel, r.door_angle))
}

/// `Bike.SidecarAngle`, the hinge Transform's: the PhysX scene's once it has moved the sidecar, else a restored bike's
/// saved one, else a fresh bike's 0. Vanilla's Load doesn't read it: a restarted server's is 0 until its first step.
pub fn sidecar_angle(world: &World, e: Entity) -> f32 {
    #[cfg(feature = "physx")]
    if let Some(a) = crate::item_physics::physx::car_door::angles(world, e) {
        return a.z;
    }
    world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.bike.as_deref()).map_or(0.0, |b| b.sidecar_angle)
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    match world.get::<Vehicle>(e).map(|v| v.kind) {
        Some(Kind::Bike { .. }) => bike(world, e, info, msg),
        Some(Kind::Snowmobile) => snowmobile(world, e, info, msg),
        Some(Kind::Submarine) => submarine(world, e, info, msg),
        Some(Kind::BatteringRam) => battering_ram(world, e, info, msg),
        Some(Kind::ModularCar) => modular_car(world, e, info, msg),
        _ if is(world, e, "DiverPropulsionVehicle") => dpv(world, e, info, msg),
        _ if is(world, e, "SiegeTower") => siege_tower(world, e, info, msg),
        _ if is(world, e, "Catapult") => catapult(world, e, info, msg),
        _ => {}
    }
}

/// The engine model with the entity's flags.
fn model(world: &World, e: Entity) -> Option<Model> {
    let mut v = world.get::<Engine>(e)?.0.clone();
    v.flags = flags::get(world, e);
    Some(v)
}

fn live(world: &World, id: NetworkableId) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id.0)).copied()
}

/// The loaded uid while that entity lives, else the child from `field`'s prefab (`OnChildAdded`).
fn child(world: &World, e: Entity, field: &str, loaded: NetworkableId) -> NetworkableId {
    if live(world, loaded).is_some() {
        return loaded;
    }
    storage_id(world, e, field).map_or(loaded, NetworkableId)
}

fn tank(world: &World, e: Entity, loaded: NetworkableId) -> NetworkableId {
    child(world, e, "fuelStoragePrefab", loaded)
}

/// `EntityFuelSystem.GetFuelAmount` and `GetFuelFraction` of tank `id`. None: the tank isn't in the world (a vector
/// bench's lone vehicle); the caller keeps the loaded value, as `heli_save`.
fn fuel(world: &World, id: NetworkableId) -> Option<(i32, f32)> {
    let item = fuel_item(world, live(world, id)?).filter(|f| f.0 >= 1);
    Some(item.map_or((0, 0.0), |(n, max)| (n, (n as f32 / max as f32).clamp(0.0, 1.0))))
}

/// `BaseVehicle.GetNetworkTime`: `cachedTime.FixedTime`.
fn network_time(world: &World, info: SaveInfo) -> f32 {
    crate::persist::clocks::fixed_time(world, info.game_time(world))
}

/// port: Bike.Save
#[crate::probe::hit]
fn bike(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let b = msg.bike.get_or_insert_default();
    b.fuel_storage_id = tank(world, e, b.fuel_storage_id);
    // Bike.GetFuelFraction: of 100, not of a stack
    b.fuel_fraction = fuel(world, b.fuel_storage_id).map_or(b.fuel_fraction, |f| (f.0 as f32 / 100.0).clamp(0.0, 1.0));
    if let Some(v) = model(world, e) {
        (b.throttle_input, b.brake_input) = (ride::throttle_input(&v), v.ride.brake);
    }
    if let Some(live) = steer_and_wheels(world, e) {
        (b.steer_input, b.drive_wheel_vel) = live;
    }
    if world.get::<Vehicle>(e).is_some_and(|v| matches!(v.kind, Kind::Bike { sidecar: true, .. })) {
        b.sidecar_angle = sidecar_angle(world, e);
        b.time = network_time(world, info);
    }
}

/// port: Snowmobile.Save
#[crate::probe::hit]
fn snowmobile(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    let s = msg.snowmobile.get_or_insert_default();
    s.storage_id = child(world, e, "itemStoragePrefab", s.storage_id);
    s.fuel_storage_id = tank(world, e, s.fuel_storage_id);
    s.fuel_fraction = fuel(world, s.fuel_storage_id).map_or(s.fuel_fraction, |f| f.1);
    if let Some(v) = model(world, e) {
        (s.steer_input, s.throttle_input, s.brake_input) = (v.ride.steer, ride::throttle_input(&v), v.ride.brake);
    }
    if let Some(vel) = drive_wheel_velocity(world, e) {
        s.drive_wheel_vel = vel;
    }
}

/// `carPhysics.DriveWheelVelocity`; `None` for a body the scene never stepped.
pub fn drive_wheel_velocity(world: &World, e: Entity) -> Option<f32> {
    Some(world.get::<Engine>(e)?.0.car.physics.as_ref()?.drive_wheel_velocity)
}

/// A bike's or car's `SteerAngle` and `DriveWheelVelocity`; `None` for a body the scene never stepped.
pub fn steer_and_wheels(world: &World, e: Entity) -> Option<(f32, f32)> {
    let v = model(world, e)?;
    let p = v.car.physics.as_ref()?;
    let bike = v.kind == rsf_vehicle::Kind::Bike;
    let wheels = if bike { rsf_vehicle::ground::bike_drive_wheel_velocity(p.drive_wheel_velocity, &v) } else { p.drive_wheel_velocity };
    Some((p.steer_angle, wheels))
}

/// port: BaseSubmarine.Save
#[crate::probe::hit]
fn submarine(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let s = msg.submarine.get_or_insert_default();
    s.fuel_storage_id = tank(world, e, s.fuel_storage_id);
    s.fuel_amount = fuel(world, s.fuel_storage_id).map_or(s.fuel_amount, |f| f.0 as f32);
    s.torpedo_storage_id = child(world, e, "torpedoStoragePrefab", s.torpedo_storage_id);
    s.item_storage_id = child(world, e, "itemStoragePrefab", s.item_storage_id);
    if let Some(v) = model(world, e) {
        let on = rsf_vehicle::engine::state(&v) == rsf_vehicle::engine::EngineState::On;
        s.throttle = if on { v.sub.throttle } else { 0.0 };
        s.up_down = rsf_vehicle::sub::up_down_input(&v, info.game_time(world));
        (s.rudder, s.oxygen) = (v.sub.rudder, v.sub.oxygen);
    }
}

/// port: BatteringRam.Save
#[crate::probe::hit]
fn battering_ram(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let fresh = msg.battering_ram.is_none();
    let r = msg.battering_ram.get_or_insert_default();
    #[cfg(feature = "physx")]
    if let Some(live) = crate::vehicle::ram_px::wheel_and_door(world, e) {
        (r.drive_wheel_vel, r.door_angle) = live;
    }
    #[cfg(feature = "physx")]
    let fresh = fresh && crate::vehicle::ram_px::wheel_and_door(world, e).is_none();
    // HasDoor: `!Reserved15`
    if flags::get(world, e) & flags::RESERVED15 != 0 {
        r.door_angle = 0.0;
    } else if fresh {
        r.door_angle = RAM_DOOR_CLOSED;
    }
    r.fuel_storage_id = tank(world, e, r.fuel_storage_id);
    r.head_id = child(world, e, "headPrefab", r.head_id);
    r.fuel_fraction = fuel(world, r.fuel_storage_id).map_or(r.fuel_fraction, |f| f.1);
    r.time = network_time(world, info);
    if let Some(v) = model(world, e) {
        (r.steer_input, r.throttle_input, r.brake_input) = (v.ride.steer, rsf_vehicle::ram::throttle_input(&v), v.ride.brake);
    }
}

/// port: ModularCar.Save — its lock is the record's (`CarLock.Save`).
#[crate::probe::hit]
fn modular_car(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let c = msg.modular_car.get_or_insert_default();
    let pooled = pooled_car_code(world);
    if !info.for_disk {
        c.lock_code = pooled;
    }
    c.fuel_storage_id = tank(world, e, c.fuel_storage_id);
    c.fuel_fraction = fuel(world, c.fuel_storage_id).map_or(c.fuel_fraction, |f| f.1);
    if let Some(v) = model(world, e) {
        let sum = |f: fn(&SeatInputs) -> f32| v.car.seats.iter().fold(0.0, |a, (_, s)| a + f(s));
        c.throttle_input = sum(|s| s.throttle).clamp(-1.0, 1.0);
        c.brake_input = sum(|s| s.brake).clamp(0.0, 1.0);
    }
    if let Some(live) = steer_and_wheels(world, e) {
        (c.steer_angle, c.drive_wheel_vel) = live;
    }
}

/// port: DiverPropulsionVehicle.Save
#[crate::probe::hit]
fn dpv(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    let d = msg.diver_propulsion_vehicle.get_or_insert_default();
    d.fuel_storage_id = tank(world, e, d.fuel_storage_id);
    if let Some((amount, fraction)) = fuel(world, d.fuel_storage_id) {
        (d.fuel_amount, d.fuel_ticks) = (amount, round_to_int(fraction * 12.0));
    }
}

/// port: SiegeTower.Save
#[crate::probe::hit]
fn siege_tower(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    let t = msg.siege_tower.get_or_insert_default();
    t.draw_bridge_id = child(world, e, "drawBridgePrefab", t.draw_bridge_id);
    t.draw_bridge2_id = child(world, e, "drawBridge2Prefab", t.draw_bridge2_id);
    t.draw_bridge3_id = child(world, e, "drawBridge3Prefab", t.draw_bridge3_id);
}

/// port: Catapult.Save — the progress and ammo type are the record's (`catapult`).
#[crate::probe::hit]
fn catapult(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    let c = msg.catapult.get_or_insert_default();
    c.ammo_storage_id = child(world, e, "ammoStoragePrefab", c.ammo_storage_id);
}
