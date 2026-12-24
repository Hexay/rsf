//! `ModularCarOven` (a camper's barbecue): its module answers for looting and switching, water puts it out.

use bevy_ecs::prelude::*;

use super::oven;
use crate::vector::RpcRead;
use crate::vehicle::camper_loot::module_can_be_looted;

pub fn is(world: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(world, e, "ModularCarOven")
}

/// `ModuleParent != null && ModuleParent.CanBeLooted(player)`.
pub fn module_allows(world: &World, e: Entity, player: Entity) -> bool {
    let module = crate::children::parent_of(world, e).filter(|&m| crate::deployable::ctx::is(world, m, "BaseVehicleModule"));
    module.is_some_and(|m| module_can_be_looted(world, m, player))
}

/// `WaterLevel.Test(transform.position, waves: true, volumes: false)`.
pub fn in_water(world: &mut World, e: Entity) -> bool {
    let (pos, _) = crate::entity::bounds::world_frame(world, e);
    crate::item_physics::live_water::water_info(world, pos, true, false).is_valid
}

/// port: ModularCarOven.SVSwitch — refused by its module or under water, before `BaseOven.SVSwitch`.
#[crate::probe::port(this = e)]
pub fn sv_switch(world: &mut World, player: Entity, e: Entity, read: RpcRead) -> rsf_net::NetResult<()> {
    if module_allows(world, e, player) && !in_water(world, e) {
        let on = rsf_net::NetReader::new(&read.0).bool()?;
        oven::sv_switch(world, player, e, on);
    }
    Ok(())
}

/// port: ModularCarOven.OnCooked — a cook step under water ends in `StopCooking`; any other oven's does nothing.
#[crate::probe::hit(vector = on_cooked_vector)]
pub fn stops_after_cook(world: &mut World, e: Entity) -> bool {
    is(world, e) && in_water(world, e)
}

/// The cook step's end, which `rsf_deploy::ovens::cook` makes of the answer.
fn on_cooked_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::{Cx, FromProbe};
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    if stops_after_cook(world, e) {
        oven::stop_cooking(world, e);
    }
    Ok(None)
}
