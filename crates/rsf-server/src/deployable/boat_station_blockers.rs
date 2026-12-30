//! A boat building station's player triggers: `StationNettingPlayerTriggers`, the boxes nobody may stand in when a boat
//! goes into edit mode, and `AutoClosePlayerTrigger`, whose players keep it open.

use bevy_ecs::prelude::*;
use rsf_physics::QueryFilter;

use super::{boat_station, ctx};
use crate::entity::trigger_frame::trigger_frame;
use crate::entity::{NetId, networkable_port};
use crate::physics::Physics;
use crate::truth::boat_fields::StationFields;

/// `AutoClosePlayerCheckTriggerCount` (server var, default).
const AUTO_CLOSE_COUNT: i32 = 2;

/// port: BoatBuildingStation.HasPlayerInsideNettingBlockerTrigger — with TriggerPlayer.InterestedInObject.
#[crate::probe::hit]
pub fn has_player_inside_netting_blocker_trigger(world: &World, station: Entity) -> bool {
    player_in_triggers(world, station, |f, path| f.netting_player_triggers.iter().any(|p| p == path))
}

/// Whether a player is in one of the station's `TriggerPlayer`s that `wanted` names.
/// TODO(exact): the triggers' contents are the last physics step's; ours are the overlaps now.
fn player_in_triggers(world: &World, station: Entity, wanted: impl Fn(&StationFields, &str) -> bool) -> bool {
    let Some(info) = ctx::prefab(world, station) else { return false };
    let Some(fields) = info.fields.base.boat_station.as_ref() else { return false };
    let phys = &world.resource::<Physics>().world;
    let frame = trigger_frame(world, station);
    let triggers = info.components.of_type("TriggerPlayer").filter(|t| t.active && wanted(fields, &t.path));
    triggers.flat_map(|t| t.world_volumes(&frame).into_iter().map(|v| (v, t.interest_layers))).any(|(volume, layers)| {
        let mut hits = Vec::new();
        phys.trigger_overlap(&volume, &QueryFilter::mask(layers), &mut hits);
        hits.into_iter().filter_map(|h| phys.describe(h)).any(|(_, owner)| is_player(world, owner))
    })
}

/// port: BoatBuildingStation.CheckAutoClose — the second pass in a row that finds neither a player in
/// `AutoClosePlayerTrigger` nor anything but the station in its build area finishes the building.
#[crate::probe::hit]
pub fn check_auto_close(world: &mut World, station: Entity) {
    let busy = player_in_triggers(world, station, |f, path| f.auto_close_player_trigger.as_deref() == Some(path))
        || boat_station::entities_in_build_area(world, station, -1, 0.0).len() > 1;
    let Some(mut placed) = world.get_mut::<crate::building::Placed>(station) else { return };
    placed.boat.auto_close_passes = if busy { 0 } else { placed.boat.auto_close_passes + 1 };
    let passes = placed.boat.auto_close_passes;
    let wanted = crate::conn::convars::int(world, "boatbuildingstation.autocloseplayerchecktriggercount", AUTO_CLOSE_COUNT);
    if !busy && passes >= wanted && super::boat_finish::finish_building(world, station, None) {
        boat_station::stop_auto_close_invoke(world, station);
    }
}

fn is_player(world: &World, owner: u64) -> bool {
    networkable_port::find(world, NetId(owner)).is_some_and(|e| {
        world.get::<crate::entity::player::Player>(e).is_some() && !crate::entity::hierarchy_port::is_npc(world, e)
    })
}
