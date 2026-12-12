//! The restored decay entities' load-time `decayVariance` draws (lockstep).

use bevy_ecs::prelude::*;

use super::decay::{DecayState, DrawnVariance};
use crate::entity::Networkable;
use crate::persist::disk::DiskOnly;

/// port: DecayEntity.ServerInit's `decayVariance = Random.Range(0.95, 1)` of each restored decay
/// entity, in load order (SaveRestore spawns in file order: the entity index). Load-time draws:
/// call before lockstep's stream (`spawn_group::junk::install`'s rule).
#[crate::probe::hit]
pub fn install(world: &mut World) {
    if !crate::determinism::lockstep_on(world) {
        return;
    }
    let all: Vec<_> = world.query_filtered::<(Entity, &Networkable), With<DiskOnly>>().iter(world).map(|(e, n)| (e.index(), e, n.prefab_id)).collect();
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let mut decay: Vec<_> = all.into_iter().filter(|d| prefabs.get(d.2).is_some_and(|i| i.is("DecayEntity"))).map(|d| (d.0, d.1)).collect();
    decay.sort_unstable();
    for (_, e) in decay {
        let v = crate::rand::range(world, "DecayEntity.ServerInit", 0.95, 1.0);
        match world.get_mut::<DecayState>(e) {
            Some(mut s) => s.variance = v,
            None => {
                world.entity_mut(e).insert(DrawnVariance(v));
            }
        }
    }
}
