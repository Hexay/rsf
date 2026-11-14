//! A world check's vanilla net id for an NPC no scenario tag names (spawn groups' dwellers and
//! dungeon scarecrows): ours' n-th NPC of a C# type is vanilla's n-th (`tests/npc_world.rs` lists
//! vanilla's from its dumps), so the census keys its invoke jitter by the right vanilla id.

use std::collections::HashMap;
use std::sync::Mutex;

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::truth::Prefabs;

#[derive(Resource, Debug, Default)]
pub struct NpcPairs {
    vanilla: HashMap<String, Vec<u64>>,
    /// Ours' ids per type in creation order; killed ones stay so later indices hold.
    ours: Mutex<HashMap<String, Vec<u64>>>,
}

impl NpcPairs {
    /// `vanilla`: each type's ids in creation order.
    pub fn new(vanilla: HashMap<String, Vec<u64>>) -> Self {
        Self { vanilla, ours: Mutex::default() }
    }

    pub fn vanilla_id(&self, world: &World, e: Entity) -> Option<u64> {
        let id = world.get::<Networkable>(e)?.id.0;
        let prefabs = world.resource::<Prefabs>();
        let ty = &prefabs.get(world.get::<Networkable>(e)?.prefab_id)?.type_name;
        let vanilla = self.vanilla.get(ty)?;
        let mut ours = self.ours.lock().ok()?;
        let ids = ours.entry(ty.clone()).or_default();
        if !ids.contains(&id) {
            let mut new: Vec<u64> = world
                .iter_entities()
                .filter_map(|r| r.get::<Networkable>().filter(|n| prefabs.get(n.prefab_id).is_some_and(|p| p.type_name == *ty)).map(|n| n.id.0))
                .filter(|i| !ids.contains(i))
                .collect();
            new.sort_unstable();
            ids.extend(new);
        }
        vanilla.get(ids.iter().position(|&x| x == id)?).copied()
    }
}
