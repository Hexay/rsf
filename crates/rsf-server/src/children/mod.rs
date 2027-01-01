//! Child entities: what an entity's spawn creates besides itself (mount points, fuel storage, map
//! markers, boat privilege, io children — vanilla's per-type `ServerInit` spawns, replayed from
//! truth's `children.json`), and the kill cascade (`DoServerDestroy` → `OnParentRemoved` →
//! `Kill`, and the types that kill what they made in `DestroyShared`). Docs:
//! docs/server/CHILDREN.md.

pub mod bone_id;
pub mod kids;
pub mod links;
pub mod mount_points;
pub mod parenting;
pub mod restored;
mod seat_pose;
mod sibling_links;
pub mod spawn;
pub mod templates;

use bevy_ecs::prelude::*;

pub use restored::spawn_for_restored;
pub use spawn::{after_first_update, spawn_for, spawn_for_group, spawn_with_first_update};
pub use templates::ChildTemplates;

use crate::entity::saved::{LimitNetworking, Restored};
use crate::entity::world_item::WorldItem;
use crate::entity::{NetId, NetIndex, Networkable};

/// Dies when that entity is killed: a parented child (`OnParentRemoved`) or one its owner kills
/// in `DestroyShared` (a vending machine's or a hackable crate's map marker).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnedBy(pub Entity);

/// The children `kill` takes down before `e`, in add order (`links::sort_in_add_order`).
pub fn children_of(world: &mut World, e: Entity) -> Vec<Entity> {
    let mut v: Vec<(NetId, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &SpawnedBy), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, _, s)| s.0 == e).map(|(c, n, _)| (n.id, c)).collect()
    });
    links::sort_in_add_order(world, e, &mut v);
    v.into_iter().map(|(_, c)| c).collect()
}

/// Whether `e`'s prefab template makes a map marker (unsaved, re-made on load).
pub fn has_marker_template(world: &World, e: Entity) -> bool {
    let Some(prefab) = crate::entity::spawn::template_id(world, e) else { return false };
    world.get_resource::<ChildTemplates>().and_then(|t| t.get(prefab)).is_some_and(|d| d.iter().any(|c| c.marker && !c.skip))
}

/// `GetParentEntity`: a template child's parent, or a restored child's (its record's `parent`).
pub fn parent_of(world: &World, e: Entity) -> Option<Entity> {
    parent_from(world.get_resource::<NetIndex>(), (world.get(e), world.get(e), world.get(e)))
}

/// [`parent_of`] with the bone it attached to (0 = the parent's root).
pub fn parent_bone_of(world: &World, e: Entity) -> Option<(Entity, u32)> {
    let index = world.get_resource::<NetIndex>();
    let bone = if let Some(c) = world.get::<crate::base::slots::Child>(e) {
        c.bone
    } else if let Some(p) = world.get::<crate::weapons::world_object::Parented>(e) {
        p.bone
    } else {
        world.get::<Restored>(e)?.0.parent.as_deref()?.bone
    };
    Some((parent_from(index, (world.get(e), world.get(e), world.get(e)))?, bone))
}

/// port: BaseEntityEx.HasEntityInParents — `ent` itself or an ancestor (a player's: its
/// `TriggerParent` parent).
#[crate::probe::hit]
pub fn has_entity_in_parents(world: &World, ent: Entity, to_find: Entity) -> bool {
    let mut at = Some(ent);
    // gotcha: bounded, so a parent cycle can't hang the frame
    for _ in 0..64 {
        let Some(e) = at else { return false };
        if e == to_find {
            return true;
        }
        at = crate::parent::of(world, e).map(|p| p.entity).or_else(|| parent_of(world, e).filter(|&p| p != e));
    }
    false
}

/// The networkables whose [`parent_of`] is `parent`, in net id order.
pub fn parented_children(world: &World, parent: Entity) -> Vec<Entity> {
    let id = world.get::<Networkable>(parent).map(|n| n.id);
    let mut v: Vec<(NetId, Entity)> = kids::candidates(world, Some(parent), id).filter(|&(_, e)| parent_of(world, e) == Some(parent)).collect();
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|(_, e)| e).collect()
}

/// Every entity some entity's [`parent_of`] points to ([`parented_children`] inverted, all at once).
pub fn parents(world: &World) -> std::collections::HashSet<Entity> {
    kids::parents(world).filter(|&(p, kids)| kids.iter().any(|&e| parent_of(world, e) == Some(p))).map(|(p, _)| p).collect()
}

/// What [`parent_of`] reads, as query data (see `base::flags::Parts`).
pub type ParentParts = (
    Option<&'static crate::base::slots::Child>,
    Option<&'static crate::weapons::world_object::Parented>,
    Option<&'static Restored>,
);

/// [`parent_of`] from its [`ParentParts`].
pub fn parent_from(index: Option<&NetIndex>, (child, parented, restored): bevy_ecs::query::QueryItem<'_, '_, ParentParts>) -> Option<Entity> {
    child
        .and_then(|c| index?.0.get(&c.parent).copied())
        .or_else(|| parented.map(|p| p.parent))
        .or_else(|| index?.0.get(&NetId(restored?.0.parent.as_deref()?.uid.0)).copied())
}

/// Saved children (a record whose `parent` is another loaded record) die with their parent.
/// Held entities (`entity::held`), Limbo entities and world items stuck to something
/// (`DroppedItem.OnParentRemoved` drops them) are left to their own paths.
pub fn link_restored(world: &mut World) {
    for (e, p) in unlinked_restored(world) {
        world.entity_mut(e).insert(SpawnedBy(p));
    }
    crate::item_physics::parented_load::link_restored(world);
    crate::entity::nested_colliders::settle_restored(world);
}

/// [`link_restored`] for `root`'s saved subtree only, ahead of the boot's pass: a PostServerLoad
/// that kills `root` (BoatAI's KillBoat) takes its saved children with it.
pub fn link_restored_under(world: &mut World, root: Entity) {
    let links = unlinked_restored(world);
    let mut under = vec![root];
    while let Some(p) = under.pop() {
        for &(e, _) in links.iter().filter(|l| l.1 == p) {
            world.entity_mut(e).insert(SpawnedBy(p));
            under.push(e);
        }
    }
}

/// Saved children not yet linked, with their loaded parent.
fn unlinked_restored(world: &mut World) -> Vec<(Entity, Entity)> {
    let links: Vec<(Entity, u64)> = world
        .query_filtered::<(Entity, &Restored), (Without<LimitNetworking>, Without<WorldItem>, Without<SpawnedBy>)>()
        .iter(world)
        .filter(|(e, _)| world.get::<crate::entity::held::Held>(*e).is_none())
        .filter_map(|(e, r)| Some((e, r.0.parent.as_deref()?.uid.0)))
        .filter(|&(_, p)| p != 0)
        .collect();
    let index = &world.resource::<NetIndex>().0;
    links.into_iter().filter_map(|(e, parent)| Some((e, *index.get(&NetId(parent))?))).collect()
}
