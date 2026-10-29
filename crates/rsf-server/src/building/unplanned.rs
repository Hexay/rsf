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

/// The parts `lifecycle::server_init` builds on; `true` when it is a decay entity, whose
/// `CheckMerge` [`after_server_init`] runs.
pub fn before_server_init(world: &mut World, e: Entity) -> bool {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else {
        return false;
    };
    let Some(c) = world.get_resource::<BuildingDefs>().and_then(|d| d.get(prefab)) else {
        return false;
    };
    let decay = world.resource::<Prefabs>().get(prefab).is_some_and(|p| p.is("DecayEntity"));
    let now = world.resource::<SimTime>().seconds();
    let demolish_seconds = world.resource::<crate::config::ServerConfig>().decay.demolish_seconds as f32;
    let block = c.is_building_block.then(|| Block {
        grade: c.default_grade().map_or(0, |g| g.grade),
        skin: 0,
        model_state: 0,
    });
    // port: DecayEntity.ServerInit — StartBeingDemolishable when not loading a save.
    let demolishable = decay && (block.is_some() || c.can_be_demolished);
    world.entity_mut(e).insert(Placed {
        construction: c.clone(),
        flags: if demolishable { flags::DEMOLISH } else { 0 },
        owner: 0,
        skin: 0,
        stop_demolishable_at: demolishable.then_some(now + demolish_seconds),
        stop_rotatable_at: None,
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
    if let Some(d) = c.door {
        world.entity_mut(e).insert(Extra::Door {
            can_npc_open: d.0,
            can_hand_open: d.1,
            is_security_door: d.2,
        });
    }
    if c.entity_type == "Workbench" {
        world.entity_mut(e).insert(Extra::Workbench);
    }
    decay
}

/// port: DecayEntity.ServerInit's `CheckMerge` once the entity's links exist.
pub fn after_server_init(world: &mut World, e: Entity, decay: bool) {
    if decay {
        super::manager::check_merge(world, e);
    }
}
