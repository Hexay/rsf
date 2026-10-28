//! What a client could know about the server right now, read straight from the World: the ids
//! the generator aims at (own player, entities by type, item and container uids).

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_server::entity::groups::SubscriberIndex;
use rsf_server::entity::inventory::PlayerInventory;
use rsf_server::entity::{NetIndex, Networkable, Transform};
use rsf_server::loot::LootInventory;
use rsf_server::net::ConnId;
use rsf_server::truth::prefabs::Prefabs;

#[derive(Debug, Default, Clone)]
pub struct View {
    pub own: Option<u64>,
    pub own_pos: Option<[f32; 3]>,
    /// Net ids by each type of the prefab's type chain, sorted for determinism.
    pub by_type: BTreeMap<String, Vec<u64>>,
    pub by_prefab: BTreeMap<u32, Vec<u64>>,
    pub entities: Vec<u64>,
    /// The player's own item uids, then any loot container's.
    pub items: Vec<u64>,
    pub containers: Vec<u64>,
    /// The player's items with a held entity: `(item uid, held entity net id)`.
    pub held: Vec<(u64, u64)>,
}

impl View {
    pub fn prefab_of(&self, id: u64) -> Option<u32> {
        self.by_prefab.iter().find(|(_, v)| v.binary_search(&id).is_ok()).map(|(p, _)| *p)
    }

    pub fn read(world: &mut World, conn: u64) -> Self {
        let mut v = View::default();
        let player = world.resource::<SubscriberIndex>().0.get(&ConnId(conn)).copied();
        if let Some(p) = player {
            v.own = world.get::<Networkable>(p).map(|n| n.id.0);
            v.own_pos = world.get::<Transform>(p).map(|t| [t.position.x, t.position.y, t.position.z]);
            if let Some(inv) = world.get::<PlayerInventory>(p) {
                for c in &inv.containers.0 {
                    v.containers.push(c.uid);
                    v.items.extend(c.items.iter().map(|i| i.uid));
                    v.held.extend(c.items.iter().filter(|i| i.held_entity != 0).map(|i| (i.uid, i.held_entity)));
                }
            }
        }
        let mut ids: Vec<(u64, Entity)> = world.resource::<NetIndex>().0.iter().map(|(k, &e)| (k.0, e)).collect();
        ids.sort_unstable();
        let prefabs = world.get_resource::<Prefabs>();
        for &(id, e) in &ids {
            v.entities.push(id);
            let prefab = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
            // Under every type of its chain: an RPC declared on a base type reaches subclasses.
            match prefabs.and_then(|p| p.get(prefab)) {
                Some(info) => {
                    for ty in std::iter::once(&info.type_name).chain(&info.chain) {
                        let ids = v.by_type.entry(ty.clone()).or_default();
                        if ids.last() != Some(&id) {
                            ids.push(id);
                        }
                    }
                }
                None => v.by_type.entry("?".into()).or_default().push(id),
            }
            v.by_prefab.entry(prefab).or_default().push(id);
        }
        let mut q = world.query::<&LootInventory>();
        let mut loot: Vec<(u64, Vec<u64>)> = q.iter(world).map(|l| (l.0.uid, l.0.items.iter().map(|i| i.uid).collect())).collect();
        loot.sort_unstable();
        for (c, items) in loot.into_iter().take(64) {
            v.containers.push(c);
            v.items.extend(items);
        }
        v
    }
}
