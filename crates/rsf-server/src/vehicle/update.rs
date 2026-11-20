//! The per-vehicle `UpdateClients` RPCs. Throttle, brake, a snowmobile's steer input and a car's
//! handbrake come from the engine model (`engine::driving_inputs`; a vehicle without one sends
//! them at rest); wheel speeds, steer angles and joint angles come from rigidbody physics we do
//! not run: vanilla's resting values (still wheels, the ram's closed door at 90°); fuel and time
//! are ours.

use bevy_ecs::prelude::*;

use super::{Kind, Vehicle};
use crate::entity::invoke_handler;
use crate::entity::rpc::rpc_to_group;
use crate::loot::LootInventory;
use crate::sim::SimTime;
use crate::truth::{Prefabs, StringPool};

/// `(throttle + 1) * 7 + (brake * 15) << 4` at rest.
const THROTTLE_AND_BRAKE_IDLE: u8 = 7;
/// `BatteringRam.DoorAngle` of a closed door (`doorPhysicsHinge.localEulerAngles.x`).
const RAM_DOOR_CLOSED: f32 = 90.0;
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
    let mut q = world.query::<(Entity, &crate::entity::Networkable, &LootInventory)>();
    let tanks: Vec<(Entity, u32, i32)> = q
        .iter(world)
        .map(|(e, n, inv)| (e, n.prefab_id, inv.0.slot(0).map_or(0, |i| inv.0.items[i].amount)))
        .collect();
    let prefabs = world.resource::<Prefabs>();
    tanks
        .into_iter()
        .find(|&(e, p, _)| {
            super::parent_of(world, e) == Some(vehicle) && prefabs.get(p).is_some_and(|i| i.path.to_lowercase().contains("fuel"))
        })
        .map_or(0, |(_, _, a)| a)
}

/// `EntityFuelSystem.GetFuelFraction`: the stack over its max stack (low grade fuel: 500).
fn fuel_fraction(world: &mut World, vehicle: Entity) -> f32 {
    (fuel_amount(world, vehicle) as f32 / 500.0).clamp(0.0, 1.0)
}

/// `BaseVehicle.GetNetworkTime` (`Time.fixedTime`).
fn network_time(world: &World) -> f32 {
    world.resource::<SimTime>().seconds()
}

/// `BaseVehicle.AnyMounted`: a rider on any of its seats.
fn any_mounted(world: &mut World, vehicle: Entity) -> bool {
    super::seats_of(world, vehicle).into_iter().any(|s| super::mount::mounted_on(world, s).is_some())
}

pub const HELI_UPDATE: &str = "PlayerHelicopter.UpdateNetwork";

/// port: PlayerHelicopter.ServerInit — `InvokeRandomized(UpdateNetwork, 0, 0.2, 0.05)` and
/// `InvokeRandomized(DecayTick, Random.Range(30, 60), 60, 6)`. Under lockstep both go on the
/// shared invoke list (their jitter is a DoTick draw; DecayTick is cadence only: its gate holds
/// for 600 s past `ServerInit`'s `realtimeSinceStartup`); else UpdateNetwork keeps the vehicle's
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

/// Lockstep's [`HELI_UPDATE`] / `RidableHorse.UpdateClients` invoke; a replay's pinned runs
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
    let t = ((f64::from(throttle) + 1.0) * 7.0) as u8;
    let b = (f64::from(brake) * 15.0) as u8;
    (t.wrapping_add(b << 4), steer, handbrake)
}

/// The horse's `currentStamina` / `currentMaxStamina` as restored (field defaults 10).
fn horse_stamina(world: &World, e: Entity) -> (f32, f32) {
    world
        .get::<crate::entity::saved::Restored>(e)
        .and_then(|r| r.0.horse.as_deref())
        .map_or((10.0, 10.0), |h| (h.stamina, h.max_stamina))
}

/// port: BatteringRam.UpdateClients — the ram's always, a horse's while ridden (`IsLeading` is not
/// ported), the others' only with a driver (a mounted rider for the DPV).
/// port: Bike.UpdateClients
/// port: Snowmobile.UpdateClients
/// port: BaseSubmarine.UpdateClients
/// port: ModularCar.UpdateClients
/// port: DiverPropulsionVehicle.SendClientUpdate
/// port: RidableHorse.UpdateClients
#[crate::probe::hit]
pub fn update_clients(world: &mut World, e: Entity) {
    update_clients_forced(world, e, false);
}

/// port: RidableHorse.PlayerDismounted's `UpdateClients(force: true)` for a replay's pinned horse
/// (no engine model: `engine::player_dismounted` sends it otherwise).
#[crate::probe::hit]
pub fn horse_dismounted(world: &mut World, seat: Entity) {
    let Some(h) = super::vehicle_of(world, seat) else { return };
    if world.get::<super::engine::Engine>(h).is_none() && world.get::<Vehicle>(h).is_some_and(|v| v.kind == Kind::Horse) {
        update_clients_forced(world, h, true);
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
        if asleep || world.get::<crate::entity::Networkable>(e).is_some_and(|n| n.creation_frame != 0) {
            let wheels = super::prefab(world, e).and_then(|i| Some(i.fields.vehicle.as_ref()?.wheel_flags.clone())).unwrap_or_default();
            for f in wheels {
                changed |= crate::base::flags::set_local(world, e, f, !asleep);
            }
        }
        if changed {
            let new = crate::base::flags::get(world, e);
            super::engine::on_flags_changed(world, e, new);
        }
        if changed || super::engine::car::has_driver(world, e) {
            world.entity_mut(e).insert(crate::entity::NetworkDirty);
        }
        return;
    }
    let sends = match kind {
        Kind::BatteringRam => true,
        Kind::Horse => force || any_mounted(world, e),
        _ => super::engine::car::has_driver(world, e),
    };
    if !sends {
        return;
    }
    let t = network_time(world);
    let (name, args) = match kind {
        Kind::BatteringRam => {
            let fuel = (fuel_fraction(world, e) * 255.0) as u8;
            let (pedals, steer, _) = inputs(world, e);
            let a = Args(Vec::new()).f(t).f(steer).b(pedals).f(0.0).b(fuel).f(RAM_DOOR_CLOSED);
            ("CLIENT_BatteringRamUpdate", a)
        }
        Kind::Bike { sidecar, sprint } => {
            let model = super::engine::bike_fuel_and_sprint(world, e);
            let fuel = model.map_or_else(|| (fuel_amount(world, e) as f32 / 100.0).clamp(0.0, 1.0), |m| m.0);
            let a = Args(Vec::new()).f(t).f(0.0).b(inputs(world, e).0).f(0.0).f(fuel);
            match (sidecar, sprint) {
                (true, _) => ("BikeUpdateSC", a.f(0.0)),
                (false, true) => ("BikeUpdateSP", a.f(model.map_or(1.0, |m| m.1))),
                (false, false) => ("BikeUpdate", a),
            }
        }
        Kind::Snowmobile => {
            let fuel = fuel_fraction(world, e);
            let (tb, steer, _) = inputs(world, e);
            ("SnowmobileUpdate", Args(Vec::new()).f(steer).b(tb).f(0.0).f(fuel))
        }
        Kind::Submarine => {
            let fuel = fuel_amount(world, e);
            let [rudder, throttle, up_down, oxygen] = super::engine::sub_inputs(world, e).unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let byte = |x: f32| ((f64::from(x) + 1.0) * 7.0) as u8;
            ("SubmarineUpdate", Args(Vec::new()).f(rudder).b(byte(throttle).wrapping_add(byte(up_down) << 4)).i(fuel).f(oxygen))
        }
        Kind::ModularCar => {
            let fuel = (fuel_fraction(world, e) * 255.0) as u8;
            let (tb, _, handbrake) = inputs(world, e);
            ("ModularCarUpdate", Args(Vec::new()).f(0.0).b(tb).f(0.0).b(fuel).bool(handbrake))
        }
        Kind::DiverPropulsion => ("CL_UpdateCosmetics", Args(Vec::new()).i(pack_neutral_inputs())),
        Kind::Horse => {
            let (stamina, max) = horse_stamina(world, e);
            let model = world.get::<super::engine::Engine>(e).map(|en| en.0.horse.update_payload());
            let (stamina, max, gait, inputs, nv) = model.unwrap_or((stamina, max, GAIT_WALK, HORSE_INPUTS_IDLE, 0));
            ("CLIENT_HorseUpdate", Args(Vec::new()).f(stamina).f(max).b(gait).b(inputs).b(nv))
        }
        Kind::PlayerHelicopter | Kind::Other => return,
    };
    let id = world.resource::<StringPool>().get(name);
    rpc_to_group(world, e, id, args.0);
}

/// port: Compression.PackVector3ToInt(Vector3.zero, -1, 1) — 10 bits per axis, x high.
#[crate::probe::hit]
fn pack_neutral_inputs() -> i32 {
    let q = (0.5f32 * 1023.0) as i32;
    (q << 20) | (q << 10) | q
}
