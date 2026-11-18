//! A world check's vanilla net id for an NPC no scenario tag names (spawn groups' dwellers and
//! dungeon scarecrows, event-spawned crews): ours' n-th NPC of a C# type (or root prefab) is
//! vanilla's n-th (`tests/npc_world.rs` lists vanilla's from its dumps, [`NpcPairs::from_invokes`]
//! from det-invokes), so the census keys its invoke jitter and order by the right vanilla id.

use std::collections::HashMap;
use std::sync::Mutex;

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::truth::Prefabs;

#[derive(Resource, Debug, Default)]
pub struct NpcPairs {
    vanilla: HashMap<String, Vec<u64>>,
    /// Keyed by prefab path, not C# type.
    by_prefab: bool,
    /// Ours' ids per key in creation order; killed ones stay so later indices hold.
    ours: Mutex<HashMap<String, Vec<u64>>>,
}

impl NpcPairs {
    /// `vanilla`: each type's ids in creation order.
    pub fn new(vanilla: HashMap<String, Vec<u64>>) -> Self {
        Self { vanilla, by_prefab: false, ours: Mutex::default() }
    }

    /// Vanilla's ids per root prefab whose path contains `under`, in net id (= creation) order,
    /// from a det run's `det-invokes.txt`.
    pub fn from_invokes(dir: &std::path::Path, under: &str) -> Option<Self> {
        let text = std::fs::read_to_string(dir.join("det-invokes.txt")).ok()?;
        let mut vanilla: HashMap<String, Vec<u64>> = HashMap::new();
        for p in text.lines().map(|l| l.split(' ').collect::<Vec<_>>()).filter(|p| p.len() >= 10 && p[1] == "InvokeHandler") {
            let Ok(id) = p[6].parse::<u64>() else { continue };
            let place = p[9..].join(" ");
            let prefab = place.split('@').next().unwrap_or_default().trim_start_matches('/');
            // a child's place nests under its parent's prefab
            if id == 0 || !prefab.contains(under) || prefab.matches(".prefab").count() != 1 {
                continue;
            }
            vanilla.entry(prefab.to_owned()).or_default().push(id);
        }
        for ids in vanilla.values_mut() {
            ids.sort_unstable();
            ids.dedup();
        }
        Some(Self { vanilla, by_prefab: true, ours: Mutex::default() })
    }

    pub fn vanilla_id(&self, world: &World, e: Entity) -> Option<u64> {
        let id = world.get::<Networkable>(e)?.id.0;
        let prefabs = world.resource::<Prefabs>();
        // InvokeLog's prefab paths are lower case
        let key_of = |n: &Networkable| prefabs.get(n.prefab_id).map(|p| if self.by_prefab { p.path.to_lowercase() } else { p.type_name.clone() });
        let key = key_of(world.get::<Networkable>(e)?)?;
        let vanilla = self.vanilla.get(&key)?;
        let mut ours = self.ours.lock().ok()?;
        let ids = ours.entry(key.clone()).or_default();
        if !ids.contains(&id) {
            let mut new: Vec<u64> = world
                .iter_entities()
                .filter_map(|r| r.get::<Networkable>().filter(|n| key_of(n).as_ref() == Some(&key)).map(|n| n.id.0))
                .filter(|i| !ids.contains(i))
                .collect();
            new.sort_unstable();
            ids.extend(new);
        }
        vanilla.get(ids.iter().position(|&x| x == id)?).copied()
    }
}

/// `e`'s vanilla net id for census draw ownership: its pair when the world has [`NpcPairs`], else `ours`.
pub fn owner_id(world: &World, e: Entity, ours: u64) -> u64 {
    world.get_resource::<NpcPairs>().and_then(|p| p.vanilla_id(world, e)).unwrap_or(ours)
}
