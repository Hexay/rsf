//! `BuildingManager.Building` (BuildingManager.cs:8-200): a building's three member lists and its
//! doors. Breadth pass: unwired; the live `building::manager::BuildingManager` keeps one list of
//! decay entities. A member's classes are passed as `Kinds` (`ent as BuildingBlock` …).

use bevy_ecs::prelude::Entity;

/// Which subclasses a `DecayEntity` is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Kinds {
    pub block: bool,
    pub privilege: bool,
    pub door: bool,
}

/// `ListHashSet` members, insertion order. Nav-mesh carvers aren't modelled.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Building {
    pub id: u32,
    pub building_privileges: Vec<Entity>,
    pub building_blocks: Vec<Entity>,
    pub decay_entities: Vec<Entity>,
    pub doors: Vec<Entity>,
}

fn add_unique(v: &mut Vec<Entity>, e: Entity) {
    if !v.contains(&e) {
        v.push(e);
    }
}

fn remove(v: &mut Vec<Entity>, e: Entity) {
    if let Some(i) = v.iter().position(|&x| x == e) {
        v.remove(i);
    }
}

crate::by_value!(Building, Self::default(), {
    id => "ID", building_privileges => "buildingPrivileges", building_blocks => "buildingBlocks",
    decay_entities => "decayEntities", doors => "doors",
});

#[crate::probe::methods]
impl Building {
    /// port: BuildingManager.Building.IsEmpty
    #[crate::probe::hit]
    pub fn is_empty(&self) -> bool {
        !self.has_building_privileges() && !self.has_building_blocks() && !self.has_decay_entities()
    }

    /// port: BuildingManager.Building.HasBuildingPrivileges
    #[crate::probe::hit]
    pub fn has_building_privileges(&self) -> bool {
        !self.building_privileges.is_empty()
    }

    /// port: BuildingManager.Building.HasBuildingBlocks
    #[crate::probe::hit]
    pub fn has_building_blocks(&self) -> bool {
        !self.building_blocks.is_empty()
    }

    /// port: BuildingManager.Building.HasDecayEntities
    #[crate::probe::hit]
    pub fn has_decay_entities(&self) -> bool {
        !self.decay_entities.is_empty()
    }

    /// port: BuildingManager.Building.AddBuildingPrivilege
    #[crate::probe::hit]
    pub fn add_building_privilege(&mut self, e: Entity) {
        add_unique(&mut self.building_privileges, e);
    }

    /// port: BuildingManager.Building.RemoveBuildingPrivilege
    #[crate::probe::hit]
    pub fn remove_building_privilege(&mut self, e: Entity) {
        remove(&mut self.building_privileges, e);
    }

    /// port: BuildingManager.Building.AddBuildingBlock
    /// TODO(exact): the `AI.useUnityNavmesh && nav_carve_use_building_optimization` carver list.
    #[crate::probe::hit]
    pub fn add_building_block(&mut self, e: Entity) {
        add_unique(&mut self.building_blocks, e);
    }

    /// port: BuildingManager.Building.RemoveBuildingBlock
    /// TODO(exact): the carver list and `UpdateNavMeshCarver` once it empties.
    #[crate::probe::hit]
    pub fn remove_building_block(&mut self, e: Entity) {
        remove(&mut self.building_blocks, e);
    }

    /// port: BuildingManager.Building.AddDecayEntity — doors also go in `doors`.
    #[crate::probe::hit]
    pub fn add_decay_entity(&mut self, e: Entity, kinds: Kinds) {
        add_unique(&mut self.decay_entities, e);
        if kinds.door {
            add_unique(&mut self.doors, e);
        }
    }

    /// port: BuildingManager.Building.RemoveDecayEntity
    #[crate::probe::hit]
    pub fn remove_decay_entity(&mut self, e: Entity, kinds: Kinds) {
        remove(&mut self.decay_entities, e);
        if kinds.door {
            remove(&mut self.doors, e);
        }
    }

    /// port: BuildingManager.Building.Add — `ent as BuildingBlock` / `as BuildingPrivlidge` null
    /// for other classes, so those adds do nothing.
    #[crate::probe::hit]
    pub fn add(&mut self, e: Entity, kinds: Kinds) {
        self.add_decay_entity(e, kinds);
        if kinds.block {
            self.add_building_block(e);
        }
        if kinds.privilege {
            self.add_building_privilege(e);
        }
    }

    /// port: BuildingManager.Building.Remove
    #[crate::probe::hit]
    pub fn remove(&mut self, e: Entity, kinds: Kinds) {
        self.remove_decay_entity(e, kinds);
        if kinds.block {
            self.remove_building_block(e);
        }
        if kinds.privilege {
            self.remove_building_privilege(e);
        }
    }
}
