//! Whose actor a contact report names.

use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::prelude::*;

use super::{Actor, Cells, Placed};

/// A reported shape of an entity's actor: a static's library part index, or a kinematic actor's
/// shape index (its kept parts in order).
pub(in crate::item_physics::physx) enum Owned {
    Part(usize),
    Kept(usize),
}

/// The entity whose actor `a` is, and which of its shapes `shape` is.
pub(in crate::item_physics::physx) fn owner(cells: &Cells, a: rsf_physx::reports::Actor, shape: u32) -> Option<(Entity, Owned)> {
    use rsf_physx::reports::Actor as Px;
    cells.entities.iter().find_map(|(e, p)| match (&p.actor, a) {
        (Actor::Statics(ids), Px::Static(id)) => ids.iter().find(|x| x.1 == id).map(|&(k, _)| (*e, Owned::Part(k))),
        (Actor::Kinematic(k), Px::Dynamic(id)) if *k == id => Some((*e, Owned::Kept(shape as usize))),
        _ => None,
    })
}

/// The entities whose actors are among `actors`.
pub(in crate::item_physics::physx) fn owners(cells: &Cells, actors: &[rsf_physx::reports::Actor]) -> EntityHashSet {
    use rsf_physx::reports::Actor as Px;
    let owns = |p: &Placed| match &p.actor {
        Actor::Statics(ids) => ids.iter().any(|x| actors.contains(&Px::Static(x.1))),
        Actor::Kinematic(id) => actors.contains(&Px::Dynamic(*id)),
        Actor::None => false,
    };
    cells.entities.iter().filter(|(_, p)| owns(p)).map(|(e, _)| *e).collect()
}

/// The uid of the entity owning contact actor `a` (a dynamic index, or −(static index + 1)).
pub(in crate::item_physics::physx) fn owner_uid(c: &Cells, a: i32) -> Option<u64> {
    let hit = |p: &&Placed| match &p.actor {
        Actor::Kinematic(id) => u32::try_from(a).is_ok_and(|a| *id == a),
        Actor::Statics(ids) => a < 0 && ids.iter().any(|&(_, id)| i64::from(id) == -i64::from(a) - 1),
        Actor::None => false,
    };
    c.entities.values().find(hit).map(|p| p.uid)
}
