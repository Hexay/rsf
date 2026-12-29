//! A construction prefab spawned without a planner (`entity.spawn`): the `ServerInit` state its
//! type gets regardless of placement — default grade, `DecayEntity.ServerInit`'s world decay
//! registration (`BuildingManager.server.Add`, no building), `StartBeingDemolishable`, door and
//! workbench extras. Without it a spawned cupboard is never visited by the decay cycle, whose
//! `BuildingPrivlidge.DecayTick` kills it within a second when no block is near.

use bevy_ecs::prelude::*;

use super::block::{Block, Decay, Extra, Placed, flags};
use super::BuildingDefs;
use crate::sim::SimTime;
use crate::truth::Prefabs;

/// The parts `lifecycle::server_init` builds on.
pub fn before_server_init(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else {
        return;
    };
    let Some(c) = world.get_resource::<BuildingDefs>().and_then(|d| d.get(prefab)) else {
        return;
    };
    let decay = world.resource::<Prefabs>().get(prefab).is_some_and(|p| p.is("DecayEntity"));
    let now = world.resource::<SimTime>().seconds();
    let demolish_seconds = world.resource::<crate::config::ServerConfig>().decay.demolish_seconds as f32;
    let block = c.is_building_block.then(|| Block {
        grade: c.default_grade().map_or(0, |g| g.grade),
        skin: 0,
        model_state: 0,
        custom_colour: 0,
        paper: [super::wallpaper::Paper::NONE; 2],
    });
    // port: DecayEntity.ServerInit — StartBeingDemolishable when not loading a save.
    let demolishable = decay && (block.is_some() || c.can_be_demolished);
    let fl = crate::base::flags::get(world, e) | if demolishable { flags::DEMOLISH } else { 0 };
    world.entity_mut(e).insert(Placed {
        construction: c.clone(),
        flags: fl,
        owner: 0,
        skin: 0,
        stop_demolishable_at: demolishable.then_some(now + demolish_seconds),
        stop_rotatable_at: None,
        boat: Default::default(),
    });
    if let Some(b) = block {
        world.entity_mut(e).insert(b);
    }
    if decay {
        world.entity_mut(e).insert(Decay {
            building_id: 0,
            time_placed: now,
        });
    }
    if c.door {
        world.entity_mut(e).insert(Extra::Door);
    }
    if c.entity_type == "Workbench" {
        world.entity_mut(e).insert(Extra::Workbench);
    }
    super::block::invoke_stops(world, e);
}
