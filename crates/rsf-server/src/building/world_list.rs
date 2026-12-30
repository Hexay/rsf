//! `BuildingManager.decayEntities`: every `DecayEntity` in no building (loot containers and barrels
//! too), a `ListHashSet`: appended, removed by moving the last one into the gap. Its order and length
//! set the frame `ServerBuildingManager.Cycle` visits each.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;

use super::{BuildingManager, Decay};

#[derive(Debug, Default)]
pub struct WorldList {
    /// `None`: a replay's entity vanilla's list held and ours lacks (no save holds it).
    list: Vec<Option<Entity>>,
    at: HashMap<Entity, usize>,
}

impl WorldList {
    pub fn add(&mut self, e: Entity) {
        if !self.at.contains_key(&e) {
            self.at.insert(e, self.list.len());
            self.list.push(Some(e));
        }
    }

    pub fn remove(&mut self, e: Entity) {
        let Some(i) = self.at.remove(&e) else { return };
        self.list.swap_remove(i);
        if let Some(&Some(moved)) = self.list.get(i) {
            self.at.insert(moved, i);
        }
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn get(&self, i: usize) -> Option<Entity> {
        self.list.get(i).copied().flatten()
    }

    pub fn contains(&self, e: Entity) -> bool {
        self.at.contains_key(&e)
    }

    /// The list as `order`, whose `None`s are entities ours lacks. Ours' own that `order` does not name take their slots.
    // TODO(exact): which slot is whose (an unsaved child's id is ours' own), and the unsaved ones vanilla adds later
    pub fn arrange(&mut self, order: impl Iterator<Item = Option<Entity>>) {
        let mut list: Vec<Option<Entity>> = order.map(|e| e.filter(|&e| self.contains(e))).collect();
        let named: HashSet<Entity> = list.iter().flatten().copied().collect();
        let mut own = self.list.iter().flatten().copied().filter(|e| !named.contains(e));
        list.iter_mut().filter(|slot| slot.is_none()).zip(own.by_ref()).for_each(|(slot, e)| *slot = Some(e));
        list.extend(own.map(Some));
        self.at = list.iter().enumerate().filter_map(|(i, e)| Some(((*e)?, i))).collect();
        self.list = list;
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
