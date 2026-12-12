//! The load-time `decayVariance` draws of a loaded world's decay entities (lockstep).

use bevy_ecs::prelude::*;

use super::decay::{DecayState, DrawnVariance};
use crate::entity::Networkable;
use crate::entity::map_spawn::SceneFields;
use crate::persist::disk::DiskOnly;

/// port: DecayEntity.ServerInit's `decayVariance = Random.Range(0.95, 1)` at SaveRestore.Load:
/// first the kept map entities (`SpawnAsMapEntity` spawns them before the records, in id order),
/// then each restored record in file order (the entity index). Load-time draws: call before
/// lockstep's stream (`spawn_group::junk::install`'s rule). det-q-mount: vanilla's 391 = 30 map
/// sirens/alarms (its first 30 records, t 0–0.016 s) + the save's 361 decay records.
#[crate::probe::hit]
pub fn install(world: &mut World) {
    if !crate::determinism::lockstep_on(world) {
        return;
    }
    let map: Vec<_> = world.query_filtered::<(Entity, &Networkable), (With<SceneFields>, Without<DiskOnly>)>().iter(world).map(|(e, n)| (n.id.0, e, n.prefab_id)).collect();
    let restored: Vec<_> = world.query_filtered::<(Entity, &Networkable), With<DiskOnly>>().iter(world).map(|(e, n)| (e.index(), e, n.prefab_id)).collect();
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let (map, restored) = (decay_sorted(prefabs, map), decay_sorted(prefabs, restored));
    for e in map.into_iter().chain(restored) {
        let v = crate::rand::range(world, "DecayEntity.ServerInit", 0.95, 1.0);
        match world.get_mut::<DecayState>(e) {
            Some(mut s) => s.variance = v,
            None => {
                world.entity_mut(e).insert(DrawnVariance(v));
            }
        }
    }
}

/// The decay entities among `v` (`(key, entity, prefab)`), by key.
fn decay_sorted<K: Ord>(prefabs: &crate::truth::Prefabs, mut v: Vec<(K, Entity, u32)>) -> Vec<Entity> {
    v.retain(|d| prefabs.get(d.2).is_some_and(|i| i.is("DecayEntity")));
    v.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    v.into_iter().map(|d| d.1).collect()
}
