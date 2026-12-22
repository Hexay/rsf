//! `BuildingManager.decayEntities`: every `DecayEntity` in no building (loot containers and barrels
//! too), a `ListHashSet`: appended, removed by moving the last one into the gap. Its order and length
//! set the frame `ServerBuildingManager.Cycle` visits each.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::{BuildingManager, Decay};

#[derive(Debug, Default)]
pub struct WorldList {
    list: Vec<Entity>,
    at: HashMap<Entity, usize>,
}

impl WorldList {
    pub fn add(&mut self, e: Entity) {
        if !self.at.contains_key(&e) {
            self.at.insert(e, self.list.len());
            self.list.push(e);
        }
    }

    pub fn remove(&mut self, e: Entity) {
        let Some(i) = self.at.remove(&e) else { return };
        self.list.swap_remove(i);
        if let Some(&moved) = self.list.get(i) {
            self.at.insert(moved, i);
        }
    }

    pub fn get(&self, i: usize) -> Option<Entity> {
        self.list.get(i).copied()
    }
}

/// DecayEntity.ServerInit's `BuildingManager.server.Add`, for one without a building. Called by
/// `lifecycle::server_init`.
pub fn server_init(world: &mut World, e: Entity) {
    if super::demolish::is_decay_entity(world, e) && world.get::<Decay>(e).is_none_or(|d| d.building_id == 0) {
        world.get_resource_or_init::<BuildingManager>().loose.add(e);
    }
}

/// DecayEntity.DoServerDestroy's `BuildingManager.server.Remove`, for one without a building.
pub fn on_kill(world: &mut World, e: Entity) {
    if let Some(mut m) = world.get_resource_mut::<BuildingManager>() {
        m.loose.remove(e);
    }
}
