//! port: VehicleSpawner — a vendor's broadcast message spawns the vehicle it names at the
//! `spawnOffset` (area cleared, players nudged off it, owner set, starting fuel). Its prefab
//! data is vehiclespawners.json (`truth::vehicle_spawners`). TODO HorseSpawner's respawning
//! (its ServerInit).

mod area;
mod vector;
pub mod vendor;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Quat, Vec3};

use crate::deployable::ctx;
use crate::entity::broadcast::{MESSAGE_MASK, vis_entities_collide};
use crate::truth::vehicle_spawners::{SpawnerDef, VehicleSpawners};

fn def(world: &World, spawner: Entity) -> Option<Arc<SpawnerDef>> {
    let id = world.get::<crate::entity::Networkable>(spawner)?.prefab_id;
    world.resource::<VehicleSpawners>().get(id)
}

/// `spawnOffset.transform.position` / `.rotation`.
fn spawn_point(world: &World, spawner: Entity, d: &SpawnerDef) -> (Vec3, Quat) {
    let (pos, rot) = crate::entity::bounds::world_frame(world, spawner);
    (pos + rot.rotate(d.spawn_offset.0), rsf_physics::math::unity::mul_hierarchy(rot, d.spawn_offset.1))
}

/// `VehicleSpawner.IVehicleSpawnUser`.
fn is_spawn_user(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "BaseVehicle") || ctx::is(world, e, "HotAirBalloon")
}

/// port: VehicleSpawner.SpawnsFor
#[crate::probe::hit]
pub fn spawns_for(world: &World, spawner: Entity, message: &str) -> bool {
    def(world, spawner).is_some_and(|d| d.objects.iter().any(|(m, _)| m == message))
}

/// port: VehicleSpawner.GetVehicleOccupying — the first spawn user with a collider on the
/// occupy layer within `occupyRadius` of the spawn point (triggers ignored).
#[crate::probe::port(this = spawner)]
pub fn get_vehicle_occupying(world: &World, spawner: Entity) -> Option<Entity> {
    let d = def(world, spawner)?;
    let (at, _) = spawn_point(world, spawner, &d);
    let volume = rsf_physics::Volume::Sphere { center: at, radius: d.occupy_radius };
    let mut ids = world.resource::<crate::physics::Physics>().world.overlap_owners(&volume, &QueryFilter::mask(d.occupy_layer));
    ids.sort_unstable();
    ids.dedup();
    let index = &world.resource::<crate::entity::NetIndex>().0;
    ids.into_iter().filter_map(|id| index.get(&crate::entity::NetId(id)).copied()).find(|&e| is_spawn_user(world, e))
}

/// port: VehicleSpawner.IsPadOccupied — an occupant not yet despawn-eligible.
#[crate::probe::port(this = spawner)]
pub fn is_pad_occupied(world: &World, spawner: Entity) -> bool {
    get_vehicle_occupying(world, spawner).is_some_and(|v| !super::base_vehicle::owner::is_despawn_eligable(world, v))
}

/// port: VehicleSpawner.IsPadUsable — `vehicle.padrepairsrequired` off, no pad, or a repaired
/// (Reserved1) pad. Gotcha: the pad is found at use, not in ServerInit (`vendor::get_vehicle_spawner`).
#[crate::probe::port(this = spawner)]
pub fn is_pad_usable(world: &World, spawner: Entity) -> bool {
    let required = world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get("vehicle.padrepairsrequired")).is_none_or(crate::conn::convars::to_bool);
    !required || find_repairable_vehicle_pad(world, spawner).is_none_or(|pad| ctx::has(world, pad, crate::base::flags::RESERVED1))
}

/// port: VehicleSpawner.FindRepairableVehiclePad
#[crate::probe::hit]
fn find_repairable_vehicle_pad(world: &World, spawner: Entity) -> Option<Entity> {
    let d = def(world, spawner)?;
    let (at, _) = spawn_point(world, spawner, &d);
    vis_entities_collide(world, at, d.occupy_radius, MESSAGE_MASK).into_iter().find(|&e| ctx::is(world, e, "RepairableVehiclePad"))
}

/// port: VehicleSpawner.OnEntityMessage — the message's vehicle, owned by the sending NPC's
/// action player.
#[crate::probe::port(this = spawner)]
pub fn on_entity_message(world: &mut World, spawner: Entity, from: Entity, msg: &str) {
    let owner = world.get::<crate::npc::talking::ActionPlayer>(from).map(|a| a.0);
    let Some(d) = def(world, spawner) else { return };
    if let Some(&(_, prefab)) = d.objects.iter().find(|(m, _)| m == msg) {
        spawn_vehicle(world, spawner, &d, prefab, owner);
    }
}

/// port: VehicleSpawner.SpawnVehicle — TODO `AddStartingFlares` (PlayerHelicopterWithFlares:
/// the Air Wolf's attack heli; no such vendor on ours' maps yet).
#[crate::probe::port(this = spawner)]
fn spawn_vehicle(world: &mut World, spawner: Entity, d: &SpawnerDef, prefab: u32, owner: Option<Entity>) -> Option<Entity> {
    area::cleanup_area(world, spawner, d, d.cleanup_radius);
    area::nudge_players_in_radius(world, spawner, d, d.spawn_nudge_radius);
    let (at, rot) = spawn_point(world, spawner, d);
    let v = crate::entity::spawn::create_entity_rotated(world, prefab, at.into(), rot)?;
    if let Some(o) = owner {
        super::base_vehicle::owner::setup_owner(world, v, o, at, d.safe_radius);
    }
    let units = starting_fuel_units(world, v);
    if units > 0 {
        super::engine::add_fuel(world, v, units);
    }
    Some(v)
}

/// port: VehicleSpawnPoint.AddStartingFuel's `StartingFuelUnits` — TODO BaseVehicle's default,
/// `floor(GetFuelCapacity() * 0.2)` (no vendor sells such a vehicle).
#[crate::probe::hit]
fn starting_fuel_units(world: &World, v: Entity) -> i32 {
    const UNITS: [(&str, i32); 7] = [
        ("Bike", 0),
        ("Snowmobile", 0),
        ("Tugboat", 0),
        ("BaseSubmarine", 50),
        ("MotorRowboat", 50),
        ("HotAirBalloon", 75),
        ("PlayerHelicopter", 100),
    ];
    UNITS.iter().find(|(t, _)| ctx::is(world, v, t)).map_or(0, |&(_, n)| n)
}
