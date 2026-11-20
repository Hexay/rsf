//! `PlayerHelicopter.Save`'s `miniCopter`: the fuel storage link and gauge. The pilot input
//! (`currentInputState` pitch/roll/yaw: `PilotInput`, `SetDefaultInputState`) is not modelled and
//! saves 0, vanilla's for a riderless helicopter.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Minicopter};

use crate::entity::{NetId, NetIndex};

/// port: PlayerHelicopter.Save
#[crate::probe::hit]
pub fn save(world: &World, heli: Entity, msg: &mut ProtoEntity) {
    let Some(gauge) = crate::vehicle::prefab(world, heli).filter(|i| i.is("PlayerHelicopter")).and_then(|i| Some(i.fields.vehicle.as_ref()?.fuel_gauge_max)) else { return };
    let tank = fuel_instance(world, heli);
    msg.mini_copter = Some(Box::new(Minicopter {
        fuel_storage_id: NetworkableId(tank.unwrap_or(0)),
        fuel_fraction: calculate_fuel_fraction(world, tank, gauge).or_else(|| restored(world, heli).map(|m| m.fuel_fraction)).unwrap_or(0.0),
        ..Default::default()
    }));
}

/// `EntityFuelSystem.fuelStorageInstance`: the engine's tank, else the parented fuel storage,
/// else the loaded `miniCopter.fuelStorageID` (`Load`'s `SetInstanceID`).
fn fuel_instance(world: &World, heli: Entity) -> Option<u64> {
    world
        .get::<super::Engine>(heli)
        .and_then(|v| v.0.fuel.tank)
        .or_else(|| crate::vehicle::loot::fuel_storage_id(world, heli))
        .or_else(|| restored(world, heli).map(|m| m.fuel_storage_id.0).filter(|&id| id != 0))
}

fn restored(world: &World, heli: Entity) -> Option<&Minicopter> {
    world.get::<crate::entity::saved::Restored>(heli)?.0.mini_copter.as_deref()
}

/// port: PlayerHelicopter.CalculateFuelFraction — `Clamp01(GetFuelAmount() / fuelGaugeMax)`.
/// None: the tank isn't built (a vector bench's lone heli node); the caller keeps the loaded value.
#[crate::probe::hit]
fn calculate_fuel_fraction(world: &World, tank: Option<u64>, gauge: f32) -> Option<f32> {
    let tank = world.resource::<NetIndex>().0.get(&NetId(tank?)).copied()?;
    let amount = super::fuel_env::fuel_item(world, tank).map_or(0, |(n, _)| if n >= 1 { n } else { 0 });
    Some((amount as f32 / gauge).clamp(0.0, 1.0))
}
