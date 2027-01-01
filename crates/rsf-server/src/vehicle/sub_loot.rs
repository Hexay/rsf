//! Who may open a submarine's storages and tank.

use bevy_ecs::prelude::*;

use super::base_vehicle::owner;
use crate::base::flags::{self, ON};

/// port: BaseSubmarine.CanBeLooted — from inside always; from outside neither a duo's nor one's whose engine runs.
#[crate::probe::hit]
pub fn can_be_looted(world: &World, sub: Entity, mounted_here: bool) -> bool {
    let internal = super::prefab(world, sub).and_then(|p| p.fields.vehicle.as_ref()).is_some_and(|v| v.internal_access_storage);
    mounted_here || !internal && !flags::has(world, sub, ON)
}

/// port: BaseSubmarine.RPC_OpenFuel — in its safe area the buyer's alone.
#[crate::probe::hit]
pub fn can_open_fuel(world: &World, sub: Entity, player: Entity, mounted_here: bool) -> bool {
    (!owner::is_safe(world, sub) || owner::creator(world, sub) == Some(player)) && can_be_looted(world, sub, mounted_here)
}
