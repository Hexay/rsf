//! The per-vehicle `UpdateClients` RPCs. Throttle, brake, a snowmobile's steer input and a car's
//! handbrake come from the engine model (`engine::driving_inputs`; a vehicle without one sends
//! them at rest); wheel speeds, steer angles and joint angles come from the PhysX scene, for a body
//! it doesn't step vanilla's resting values (still wheels, the ram's closed door at 90°); fuel and
//! time are ours.

use bevy_ecs::prelude::*;

use super::{Kind, Vehicle};
use crate::entity::invoke_handler;
use crate::entity::net_cached::with_query;
use crate::entity::rpc::rpc_to_group;
use crate::loot::LootInventory;
use crate::truth::{Prefabs, StringPool};

/// `(throttle + 1) * 7 + (brake * 15) << 4` at rest.
const THROTTLE_AND_BRAKE_IDLE: u8 = 7;
/// `BatteringRam.DoorAngle` of a closed door (`doorPhysicsHinge.localEulerAngles.x`).
pub(super) const RAM_DOOR_CLOSED: f32 = 90.0;
/// `RidableHorse.GaitType.Walk`.
const GAIT_WALK: u8 = 0;
/// `throttle + 1 | (steer + 1) << 2 | (avoidance + 1) << 4` with no input.
const HORSE_INPUTS_IDLE: u8 = 1 | (1 << 2) | (1 << 4);

struct Args(Vec<u8>);

impl Args {
    fn f(mut self, v: f32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn b(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }
    fn i(mut self, v: i32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn bool(self, v: bool) -> Self {
        self.b(u8::from(v))
    }
}

/// The amount in slot 0 of the vehicle's fuel storage child (`EntityFuelSystem.GetFuelAmount`).
fn fuel_amount(world: &mut World, vehicle: Entity) -> i32 {
    with_query::<(Entity, &crate::entity::Networkable, &LootInventory), (), _>(world, |q, world| {
        let prefabs = world.resource::<Prefabs>();
        q.iter(world)
            .find(|&(e, n, _)| super::parent_of(world, e) == Some(vehicle) && prefabs.get(n.prefab_id).is_some_and(|i| is_fuel_path(&i.path)))
            .map_or(0, |(_, _, inv)| inv.0.slot(0).map_or(0, |i| inv.0.items[i].amount))
    })
}

/// `path.to_lowercase().contains("fuel")`, without allocating for an ASCII path.
fn is_fuel_path(path: &str) -> bool {
    if !path.is_ascii() {
        return path.to_lowercase().contains("fuel");
    }
    path.as_bytes().windows(4).any(|w| w.eq_ignore_ascii_case(b"fuel"))
}

/// `EntityFuelSystem.GetFuelFraction`: the stack over its max stack (low grade fuel: 500).
fn fuel_fraction(world: &mut World, vehicle: Entity) -> f32 {
    (fuel_amount(world, vehicle) as f32 / 500.0).clamp(0.0, 1.0)
}

/// `BaseVehicle.GetNetworkTime` (`Time.fixedTime`).
fn network_time(world: &World) -> f32 {
    crate::clocks::fixed::fixed_time(world)
}

pub const HELI_UPDATE: &str = "PlayerHelicopter.UpdateNetwork";

/// port: PlayerHelicopter.ServerInit — `InvokeRandomized(UpdateNetwork, 0, 0.2, 0.05)` and
/// `InvokeRandomized(DecayTick, Random.Range(30, 60), 60, 6)`. Under lockstep both go on the
/// shared invoke list (their jitter is a DoTick draw; DecayTick: `vehicle::decay`); else UpdateNetwork keeps the vehicle's
/// own cadence (`vehicle::frame`).
#[crate::probe::hit]
pub fn heli_server_init(world: &mut World, e: Entity) {
    let decay = crate::rand::unpinned_range(world, "PlayerHelicopter.ServerInit", 30.0, 60.0);
    if !world.contains_resource::<invoke_handler::InvokeHandler>() {
        return;
    }
    invoke_handler::invoke_randomized(world, e, HELI_UPDATE, 0.0, 0.2, 0.05);
    invoke_handler::invoke_randomized(world, e, "PlayerHelicopter.DecayTick", decay, 60.0, 6.0);
    if let Some(mut v) = world.get_mut::<Vehicle>(e) {
        v.lockstep = true;
    }
}

pub const SUB_UPDATE: &str = "BaseSubmarine.UpdateClients";

/// port: BaseSubmarine.ServerInit — `InvokeRandomized(UpdateClients, 0, 0.15, 0.02)` and
/// `InvokeRandomized(SubmarineDecay, Random.Range(30, 60), 60, 6)`, on the shared list under
/// lockstep as [`heli_server_init`]'s.
#[crate::probe::hit]
pub fn sub_server_init(world: &mut World, e: Entity) {
    let decay = crate::rand::unpinned_range(world, "BaseSubmarine.ServerInit", 30.0, 60.0);
    if !world.contains_resource::<invoke_handler::InvokeHandler>() {
        return;
    }
    invoke_handler::invoke_randomized(world, e, SUB_UPDATE, 0.0, 0.15, 0.02);
    invoke_handler::invoke_randomized(world, e, "BaseSubmarine.SubmarineDecay", decay, 60.0, 6.0);
    if let Some(mut v) = world.get_mut::<Vehicle>(e) {
        v.lockstep = true;
    }
}

/// Lockstep's [`HELI_UPDATE`] / [`SUB_UPDATE`] / `RidableHorse.UpdateClients` invoke; a replay's pinned runs
/// replace it (`track::UpdatePins`).
pub fn lockstep_update_invoke(world: &mut World, e: Entity) {
    if world.get::<super::track::UpdatePins>(e).is_none() {
        update_clients(world, e);
    }
}

/// `(byte)((throttle + 1) * 7) + ((byte)(brake * 15) << 4)` from the engine model, at rest
/// without one; with the steer input and handbrake.
fn inputs(world: &mut World, e: Entity) -> (u8, f32, bool) {
    let Some(([throttle, brake, steer], handbrake)) = super::engine::driving_inputs(world, e) else {
        return (THROTTLE_AND_BRAKE_IDLE, 0.0, false);
    };
    let t = crate::math::cast::f64_u8((f64::from(throttle) + 1.0) * 7.0);
    let b = crate::math::cast::f64_u8(f64::from(brake) * 15.0);
    (t.wrapping_add(b << 4), steer, handbrake)
}

/// The horse's `currentStamina` / `currentMaxStamina` as restored, else the prefab's.
fn horse_stamina(world: &World, e: Entity) -> (f32, f32) {
    world
        .get::<crate::entity::saved::Restored>(e)
        .and_then(|r| r.0.horse.as_deref())
        .map_or_else(
            || {
                let spawned = rsf_vehicle::horse::Horse::new(0);
                (spawned.stamina, spawned.max_stamina)
            },
            |h| (h.stamina, h.max_stamina),
        )
}

/// The vehicle's `UpdateClients` invoke, per class: the ram's always, a horse's while ridden or
/// led, the others' only with a driver (a mounted rider for the DPV).
pub fn update_clients(world: &mut World, e: Entity) {
    match world.get::<Vehicle>(e).map(|v| v.kind) {
        Some(Kind::BatteringRam) => ram_update_clients(world, e),
        Some(Kind::Bike { .. }) => bike_update_clients(world, e),
        Some(Kind::Snowmobile) => snowmobile_update_clients(world, e),
        Some(Kind::Submarine) => submarine_update_clients(world, e),
        Some(Kind::ModularCar) => car_update_clients(world, e),
        Some(Kind::Horse) => horse_update_clients(world, e),
        Some(Kind::Train) => super::engine::train_car::update_clients(world, e),
        _ => update_clients_forced(world, e, false),
    }
}

/// port: BatteringRam.UpdateClients
#[crate::probe::hit]
fn ram_update_clients(world: &mut World, e: Entity) {
    update_clients_forced(world, e, false);
}

/// port: Bike.UpdateClients
#[crate::probe::hit]
fn bike_update_clients(world: &mut World, e: Entity) {
    update_clients_forced(world, e, false);
}

/// port: Snowmobile.UpdateClients
#[crate::probe::hit]
fn snowmobile_update_clients(world: &mut World, e: Entity) {
    update_clients_forced(world, e, false);
}

/// port: BaseSubmarine.UpdateClients
#[crate::probe::hit]
fn submarine_update_clients(world: &mut World, e: Entity) {
    update_clients_forced(world, e, false);
}

/// port: ModularCar.UpdateClients
#[crate::probe::hit]
fn car_update_clients(world: &mut World, e: Entity) {
    update_clients_forced(world, e, false);
}

/// port: RidableHorse.UpdateClients()
#[crate::probe::hit]
fn horse_update_clients(world: &mut World, e: Entity) {
    horse_update_clients_force(world, e, false);
}

/// port: RidableHorse.UpdateClients(Boolean)
#[crate::probe::hit]
fn horse_update_clients_force(world: &mut World, e: Entity, force: bool) {
    update_clients_forced(world, e, force);
}

/// port: RidableHorse.PlayerDismounted's `UpdateClients(force: true)` for a replay's pinned horse
/// (no engine model: `engine::player_dismounted` sends it otherwise).
#[crate::probe::hit]
pub fn horse_dismounted(world: &mut World, seat: Entity) {
    let Some(h) = super::vehicle_of(world, seat) else { return };
    if world.get::<super::engine::Engine>(h).is_none() && world.get::<Vehicle>(h).is_some_and(|v| v.kind == Kind::Horse) {
        horse_update_clients_force(world, h, true);
    }
}

fn update_clients_forced(world: &mut World, e: Entity, force: bool) {
    let Some(kind) = world.get::<Vehicle>(e).map(|v| v.kind) else { return };
    // port: PlayerHelicopter.UpdateNetwork — the body is not simulated: a heli we spawned rests on
    // all wheels; a save-restored one keeps its saved wheel flags (vanilla's resting contacts are
    // physics: a front wheel only); none while `SleepWheels` has them off; a network update with
    // a driver, else only on a flag change
    if kind == Kind::PlayerHelicopter {
        let mut changed = false;
        let asleep = world.get::<super::engine::Engine>(e).is_some_and(|en| en.0.heli.wheels_asleep);
        #[cfg(feature = "physx")]
        let simulated = super::heli_px::grounded_wheels(world, e);
        #[cfg(not(feature = "physx"))]
        let simulated: Option<Vec<bool>> = None;
        if let Some(on) = simulated {
            let wheels = super::prefab(world, e).and_then(|i| Some(i.fields.vehicle.as_ref()?.wheel_flags.clone())).unwrap_or_default();
            for (f, on) in wheels.into_iter().zip(on) {
                changed |= crate::base::flags::set_local(world, e, f, on);
            }
        } else if asleep || world.get::<crate::entity::Networkable>(e).is_some_and(|n| n.creation_frame != 0) {
            let wheels = super::prefab(world, e).and_then(|i| Some(i.fields.vehicle.as_ref()?.wheel_flags.clone())).unwrap_or_default();
            for f in wheels {
                changed |= crate::base::flags::set_local(world, e, f, !asleep);
            }
        }
        if changed {
            let new = crate::base::flags::get(world, e);
            super::engine::on_flags_changed(world, e, new);
        }
        if super::engine::car::has_driver(world, e) {
            world.entity_mut(e).insert(crate::entity::NetworkDirty);
        } else if changed {
            let flags = crate::base::flags::get(world, e);
            crate::guns::broadcast::send_flags(world, e, flags);
        }
        return;
    }
    let sends = match kind {
        Kind::BatteringRam => true,
        Kind::Horse => force || super::base_vehicle::any_mounted(world, e) || crate::emit::live::getters::horse_is_leading(world, e),
        _ => super::engine::car::has_driver(world, e),
    };
    if !sends {
        return;
    }
    let t = network_time(world);
    let (name, args) = match kind {
        Kind::BatteringRam => {
            let fuel = crate::math::cast::f32_u8(fuel_fraction(world, e) * 255.0);
            let (pedals, steer, _) = inputs(world, e);
            let (wheel_vel, door) = super::engine::ground_save::ram_wheel_and_door(world, e);
            let a = Args(Vec::new()).f(t).f(steer).b(pedals).f(wheel_vel).b(fuel).f(door);
            ("CLIENT_BatteringRamUpdate", a)
        }
        Kind::Bike { sidecar, sprint } => {
            let model = super::engine::bike_fuel_and_sprint(world, e);
            let fuel = model.map_or_else(|| (fuel_amount(world, e) as f32 / 100.0).clamp(0.0, 1.0), |m| m.0);
            let (steer, wheel_vel) = super::engine::ground_save::steer_and_wheels(world, e).unwrap_or_default();
            let a = Args(Vec::new()).f(t).f(steer).b(inputs(world, e).0).f(wheel_vel).f(fuel);
            match (sidecar, sprint) {
                (true, _) => ("BikeUpdateSC", a.f(super::engine::ground_save::sidecar_angle(world, e))),
                (false, true) => ("BikeUpdateSP", a.f(model.map_or(1.0, |m| m.1))),
                (false, false) => ("BikeUpdate", a),
            }
        }
        Kind::Snowmobile => {
            let fuel = fuel_fraction(world, e);
            let (tb, steer, _) = inputs(world, e);
            let wheel_vel = super::engine::ground_save::drive_wheel_velocity(world, e).unwrap_or(0.0);
            ("SnowmobileUpdate", Args(Vec::new()).f(steer).b(tb).f(wheel_vel).f(fuel))
        }
        Kind::Submarine => {
            let fuel = fuel_amount(world, e);
            let [rudder, throttle, up_down, oxygen] = super::engine::sub_inputs(world, e).unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let byte = |x: f32| crate::math::cast::f64_u8((f64::from(x) + 1.0) * 7.0);
            ("SubmarineUpdate", Args(Vec::new()).f(rudder).b(byte(throttle).wrapping_add(byte(up_down) << 4)).i(fuel).f(oxygen))
        }
        Kind::ModularCar => {
            let fuel = crate::math::cast::f32_u8(fuel_fraction(world, e) * 255.0);
            let (tb, _, handbrake) = inputs(world, e);
            let (steer, wheel_vel) = super::engine::ground_save::steer_and_wheels(world, e).unwrap_or_default();
            ("ModularCarUpdate", Args(Vec::new()).f(steer).b(tb).f(wheel_vel).b(fuel).bool(handbrake))
        }
        Kind::DiverPropulsion => ("CL_UpdateCosmetics", Args(Vec::new()).i(pack_neutral_inputs())),
        Kind::Horse => {
            let (stamina, max) = horse_stamina(world, e);
            let model = world.get::<super::engine::Engine>(e).map(|en| en.0.horse.update_payload());
            let (stamina, max, gait, inputs, nv) = model.unwrap_or((stamina, max, GAIT_WALK, HORSE_INPUTS_IDLE, 0));
            ("CLIENT_HorseUpdate", Args(Vec::new()).f(stamina).f(max).b(gait).b(inputs).b(nv))
        }
        Kind::PlayerHelicopter | Kind::Train | Kind::Other => return,
    };
    let id = world.resource::<StringPool>().get(name);
    rpc_to_group(world, e, id, args.0);
}

/// port: Compression.PackVector3ToInt(Vector3,float,float) (Vector3.zero, -1, 1) — 10 bits per axis, x high.
/// port: DiverPropulsionVehicle.SendClientUpdate — its `CL_UpdateCosmetics` payload (a DPV only;
/// unproven: no regress entry or vector reaches it).
#[crate::probe::hit]
fn pack_neutral_inputs() -> i32 {
    let q = (0.5f32 * 1023.0) as i32; // as-ok: a constant
    (q << 20) | (q << 10) | q
}
