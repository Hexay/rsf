//! Server-state invariants cheap enough to check after every op: finite positions, no negative
//! item amounts, no item in two places, one networkable per net id, bounded entity counts.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_server::combat::corpse::PlayerCorpse;
use rsf_server::entity::inventory::PlayerInventory;
use rsf_server::entity::world_item::WorldItem;
use rsf_server::entity::{NetIndex, Networkable, Transform};
use rsf_server::item::{Item, ItemContainer};
use rsf_server::loot::LootInventory;
use rsf_server::physics::Physics;
use rsf_server::truth::prefabs::Prefabs;

use crate::failure::Failure;

/// Entities a run may add over its warm world before it counts as unbounded.
const GROWTH: usize = 50_000;

/// Dynamic colliders past the entity count's own growth before they count as leaked.
const COLLIDER_SLACK: usize = 1000;

#[derive(Debug, Default, Clone)]
pub struct Baseline {
    pub entities: usize,
    pub colliders: usize,
}

impl Baseline {
    pub fn take(world: &mut World) -> Self {
        Self { entities: world.entities().count_spawned() as usize, colliders: colliders(world) }
    }
}

fn colliders(world: &World) -> usize {
    world.get_resource::<Physics>().map_or(0, |p| p.world.dynamic_count())
}

/// The first breach of each invariant, so an allowed one does not hide the others.
pub fn check(world: &mut World, base: &Baseline) -> Vec<Failure> {
    let mut v: Vec<Failure> = [positions(world), net_ids(world)].into_iter().filter_map(Result::err).collect();
    v.extend(items(world));
    let n = world.entities().count_spawned() as usize;
    if n > base.entities + GROWTH {
        v.push(Failure::Growth { what: "entities".into(), detail: format!("{} → {n}", base.entities) });
    }
    let c = colliders(world);
    if c.saturating_sub(base.colliders) > n.saturating_sub(base.entities) + COLLIDER_SLACK {
        v.push(Failure::Growth {
            what: "dynamic-colliders".into(),
            detail: format!("colliders {} → {c} while entities {} → {n}", base.colliders, base.entities),
        });
    }
    v
}

fn type_name(world: &World, e: Entity) -> String {
    let prefab = world.get::<Networkable>(e).map(|n| n.prefab_id);
    prefab
        .and_then(|id| world.get_resource::<Prefabs>().and_then(|p| p.get(id)))
        .map_or_else(|| format!("prefab{}", prefab.unwrap_or(0)), |p| p.type_name.clone())
}

fn positions(world: &mut World) -> Result<(), Failure> {
    let mut q = world.query::<(Entity, &Transform)>();
    let bad = q.iter(world).find(|(_, t)| {
        let (p, r) = (t.position, t.rotation);
        ![p.x, p.y, p.z, r.x, r.y, r.z].iter().all(|v| v.is_finite())
    });
    match bad {
        Some((e, t)) => Err(Failure::Invariant {
            what: format!("non-finite-transform-{}", type_name(world, e)),
            detail: format!("{e:?} {:?}", t),
        }),
        None => Ok(()),
    }
}

/// Every item uid in every container the server keeps, nested contents included.
fn items(world: &mut World) -> Vec<Failure> {
    let mut seen: HashMap<u64, String> = HashMap::new();
    let (mut negative, mut twice) = (None, None);
    let mut visit = |item: &Item, place: &str| {
        if item.amount < 0 && negative.is_none() {
            negative = Some(format!("item {} ({}) amount {} in {place}", item.uid, item.itemid, item.amount));
        }
        if let Some(prev) = seen.insert(item.uid, place.to_owned())
            && twice.is_none()
        {
            twice = Some(format!("item {} ({}) in {prev} and {place}", item.uid, item.itemid));
        }
    };
    let mut q = world.query::<(Entity, &PlayerInventory)>();
    for (e, inv) in q.iter(world) {
        for c in &inv.containers.0 {
            walk(c, &format!("{e:?} inventory {}", c.uid), &mut visit);
        }
    }
    let mut q = world.query::<(Entity, &LootInventory)>();
    for (e, l) in q.iter(world) {
        walk(&l.0, &format!("{e:?} loot {}", l.0.uid), &mut visit);
    }
    let mut q = world.query::<(Entity, &PlayerCorpse)>();
    for (e, c) in q.iter(world) {
        for c in &c.containers {
            walk(c, &format!("{e:?} corpse {}", c.uid), &mut visit);
        }
    }
    let mut q = world.query::<(Entity, &WorldItem)>();
    for (e, w) in q.iter(world) {
        let place = format!("{e:?} world item");
        visit(&w.0, &place);
        if let Some(c) = &w.0.contents {
            walk(c, &place, &mut visit);
        }
    }
    [("negative-amount", negative), ("item-in-two-places", twice)]
        .into_iter()
        .filter_map(|(what, d)| d.map(|detail| Failure::Invariant { what: what.into(), detail }))
        .collect()
}

fn walk(c: &ItemContainer, place: &str, visit: &mut impl FnMut(&Item, &str)) {
    for i in &c.items {
        visit(i, place);
        if let Some(inner) = &i.contents {
            walk(inner, &format!("{place} > {}", i.uid), visit);
        }
    }
}

fn net_ids(world: &mut World) -> Result<(), Failure> {
    let bad = |what: &str, detail: String| Err(Failure::Invariant { what: what.into(), detail });
    let mut q = world.query::<(Entity, &Networkable)>();
    let mut by_id: HashMap<u64, Entity> = HashMap::new();
    for (e, n) in q.iter(world) {
        if let Some(prev) = by_id.insert(n.id.0, e) {
            return bad("duplicate-net-id", format!("{} on {prev:?} and {e:?}", n.id.0));
        }
    }
    let index = &world.resource::<NetIndex>().0;
    for (id, &e) in index {
        match world.get::<Networkable>(e) {
            None => return bad("stale-net-index", format!("{} → {e:?} (gone or not networkable)", id.0)),
            Some(n) if n.id != *id => return bad("net-index-mismatch", format!("{} → {e:?} has {}", id.0, n.id.0)),
            Some(_) => {}
        }
    }
    if let Some((&id, &e)) = by_id.iter().find(|(id, _)| !index.contains_key(&rsf_server::entity::NetId(**id))) {
        return bad("unindexed-networkable", format!("{id} on {e:?}"));
    }
    Ok(())
}
