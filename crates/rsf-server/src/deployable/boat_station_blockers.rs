//! A boat building station's `StationNettingPlayerTriggers`: the boxes nobody may stand in when a boat goes into edit mode.

use bevy_ecs::prelude::*;
use rsf_physics::QueryFilter;

use super::ctx;
use crate::entity::trigger_frame::trigger_frame;
use crate::entity::{NetId, networkable_port};
use crate::physics::Physics;

/// port: BoatBuildingStation.HasPlayerInsideNettingBlockerTrigger — with TriggerPlayer.InterestedInObject.
/// TODO(exact): the triggers' contents are the last physics step's; ours are the overlaps now.
#[crate::probe::hit]
pub fn has_player_inside_netting_blocker_trigger(world: &World, station: Entity) -> bool {
    let Some(info) = ctx::prefab(world, station) else { return false };
    let Some(fields) = info.fields.base.boat_station.as_ref() else { return false };
    let phys = &world.resource::<Physics>().world;
    let frame = trigger_frame(world, station);
    let blockers = info.components.of_type("TriggerPlayer").filter(|t| t.active && fields.netting_player_triggers.contains(&t.path));
    blockers.flat_map(|t| t.world_volumes(&frame).into_iter().map(|v| (v, t.interest_layers))).any(|(volume, layers)| {
        let mut hits = Vec::new();
        phys.trigger_overlap(&volume, &QueryFilter::mask(layers), &mut hits);
        hits.into_iter().filter_map(|h| phys.describe(h)).any(|(_, owner)| is_player(world, owner))
    })
}

fn is_player(world: &World, owner: u64) -> bool {
    networkable_port::find(world, NetId(owner)).is_some_and(|e| {
        world.get::<crate::entity::player::Player>(e).is_some() && !crate::entity::hierarchy_port::is_npc(world, e)
    })
}
