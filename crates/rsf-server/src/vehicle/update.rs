//! The per-vehicle `UpdateClients` RPCs. Driving inputs, wheel speeds and joint angles come from
//! rigidbody physics we do not run: at rest they are vanilla's resting values (no throttle or
//! steer, still wheels, the ram's closed door at 90°); fuel and time are ours.

use bevy_ecs::prelude::*;

use super::{Kind, Vehicle};
use crate::entity::rpc::rpc_to_group;
use crate::loot::LootInventory;
use crate::sim::SimTime;
use crate::truth::{Prefabs, StringPool};

/// `(throttle + 1) * 7 + (brake * 15) << 4` at rest.
const THROTTLE_AND_BRAKE_IDLE: u8 = 7;
/// `BatteringRam.DoorAngle` of a closed door (`doorPhysicsHinge.localEulerAngles.x`).
const RAM_DOOR_CLOSED: f32 = 90.0;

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

/// port: BatteringRam.UpdateClients, Bike.UpdateClients, Snowmobile.UpdateClients,
/// BaseSubmarine.UpdateClients, ModularCar.UpdateClients, DiverPropulsionVehicle.SendClientUpdate
/// — the ram's always, the others' only with a driver (a mounted rider for the DPV).
pub fn update_clients(world: &mut World, e: Entity) {
    let Some(kind) = world.get::<Vehicle>(e).map(|v| v.kind) else { return };
    if kind != Kind::BatteringRam && !super::has_driver(world, e) {
        return;
    }
    // port: PlayerHelicopter.UpdateNetwork — the wheels' grounded flags are physics.
    if kind == Kind::PlayerHelicopter {
        world.entity_mut(e).insert(crate::entity::NetworkDirty);
        return;
    }
    let t = network_time(world);
    let (name, args) = match kind {
        Kind::BatteringRam => {
            let fuel = (fuel_fraction(world, e) * 255.0) as u8;
            let a = Args(Vec::new()).f(t).f(0.0).b(THROTTLE_AND_BRAKE_IDLE).f(0.0).b(fuel).f(RAM_DOOR_CLOSED);
            ("CLIENT_BatteringRamUpdate", a)
        }
        Kind::Bike { sidecar, sprint } => {
            let fuel = if sprint { 1.0 } else { (fuel_amount(world, e) as f32 / 100.0).clamp(0.0, 1.0) };
            let a = Args(Vec::new()).f(t).f(0.0).b(THROTTLE_AND_BRAKE_IDLE).f(0.0).f(fuel);
            match (sidecar, sprint) {
                (true, _) => ("BikeUpdateSC", a.f(0.0)),
                (false, true) => ("BikeUpdateSP", a.f(1.0)),
                (false, false) => ("BikeUpdate", a),
            }
        }
        Kind::Snowmobile => {
            let fuel = fuel_fraction(world, e);
            ("SnowmobileUpdate", Args(Vec::new()).f(0.0).b(THROTTLE_AND_BRAKE_IDLE).f(0.0).f(fuel))
        }
        Kind::Submarine => {
            let fuel = fuel_amount(world, e);
            ("SubmarineUpdate", Args(Vec::new()).f(0.0).b(THROTTLE_AND_BRAKE_IDLE | (7 << 4)).i(fuel).f(1.0))
        }
        Kind::ModularCar => {
            let fuel = (fuel_fraction(world, e) * 255.0) as u8;
            ("ModularCarUpdate", Args(Vec::new()).f(0.0).b(THROTTLE_AND_BRAKE_IDLE).f(0.0).b(fuel).bool(false))
        }
        Kind::DiverPropulsion => ("CL_UpdateCosmetics", Args(Vec::new()).i(pack_neutral_inputs())),
        Kind::PlayerHelicopter | Kind::Other => return,
    };
    let id = world.resource::<StringPool>().get(name);
    rpc_to_group(world, e, id, args.0);
}

/// port: Compression.PackVector3ToInt(Vector3.zero, -1, 1) — 10 bits per axis, x high.
fn pack_neutral_inputs() -> i32 {
    let q = (0.5f32 * 1023.0) as i32;
    (q << 20) | (q << 10) | q
}
