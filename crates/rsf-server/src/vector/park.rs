//! Bench entities on a net id a vector's `pre` names: vanilla's capture boots the m2 save, the bench
//! boots the map procedurally, so a `BaseEntity.saveList` root's boot entities share ids with other
//! bench entities. Parked while the vector runs (out of `NetIndex`, their group and physics, hidden
//! from queries by `Disabled`) so the nodes build from their records as usual, then put back.

use bevy_ecs::entity_disabling::Disabled;
use bevy_ecs::prelude::{Entity, World};
use rsf_vectors::Vector;

use crate::entity::colliders::{EntityColliders, EntityTriggers};
use crate::entity::{NetId, NetIndex, Networkable};

pub struct Parked {
    e: Entity,
    id: NetId,
    group: Option<u32>,
    colliders: bool,
}

/// Parks every bench entity holding a net id `v` builds on (a node's, a rider's seat, one around) into `out`.
pub fn park(world: &mut World, v: &Vector, out: &mut Vec<Parked>) {
    let index = &world.resource::<NetIndex>().0;
    let seats: std::collections::BTreeSet<u64> = super::seat::unbuilt(v).into_iter().map(|(_, seat)| seat).collect();
    let ids = v.pre.nodes.iter().chain(&v.around).filter_map(|n| n.id).chain(seats);
    let hits: Vec<(Entity, NetId)> = ids.filter_map(|id| index.get(&NetId(id)).map(|&e| (e, NetId(id)))).collect();
    for (e, id) in hits {
        if world.get_entity(e).is_err() {
            continue;
        }
        let group = world.get_mut::<Networkable>(e).and_then(|mut n| n.group.take());
        if let Some(g) = group {
            world.resource_mut::<crate::entity::groups::Groups>().leave(g, id);
        }
        let colliders = world.get::<EntityColliders>(e).is_some() || world.get::<EntityTriggers>(e).is_some();
        crate::entity::colliders::remove_prefab_colliders(world, e);
        world.resource_mut::<NetIndex>().0.remove(&id);
        world.entity_mut(e).insert(Disabled);
        out.push(Parked { e, id, group, colliders });
    }
}

/// Puts parked entities back, after the vector's own entities are gone.
pub fn unpark(world: &mut World, parked: Vec<Parked>) {
    for p in parked {
        world.entity_mut(p.e).remove::<Disabled>();
        world.resource_mut::<NetIndex>().0.insert(p.id, p.e);
        if let Some(g) = p.group {
            if let Some(mut n) = world.get_mut::<Networkable>(p.e) {
                n.group = Some(g);
            }
            world.resource_mut::<crate::entity::groups::Groups>().join(g, p.id);
        }
        if p.colliders {
            crate::entity::colliders::add_colliders(world, p.e);
        }
    }
}
