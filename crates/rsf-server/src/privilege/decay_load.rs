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
    let mut restored: Vec<_> = world.query_filtered::<(Entity, &Networkable), With<DiskOnly>>().iter(world).map(|(e, n)| ((e.index(), 0), e, n.prefab_id)).collect();
    let made: Vec<_> = restored.iter().flat_map(|&((i, _), e, _)| made_by_record(world, e).into_iter().map(move |(n, c, p)| ((i, n), c, p))).collect();
    restored.extend(made);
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

/// The unsaved containers `e`'s own ServerInit spawns before the next record (MiningQuarry.SpawnChildEntities: the
/// hopper, then the fuel storage), as `(order, entity, prefab)`.
fn made_by_record(world: &World, e: Entity) -> Vec<(u32, Entity, u32)> {
    let Some(q) = world.get::<crate::deployable::quarry::Quarry>(e) else { return Vec::new() };
    let made = [(1, q.hopper), (2, q.fuel_storage)];
    made.into_iter().filter_map(|(n, c)| Some((n, c?, world.get::<Networkable>(c?)?.prefab_id))).collect()
}

/// The decay entities among `v` (`(key, entity, prefab)`), by key.
fn decay_sorted<K: Ord>(prefabs: &crate::truth::Prefabs, mut v: Vec<(K, Entity, u32)>) -> Vec<Entity> {
    v.retain(|d| prefabs.get(d.2).is_some_and(|i| i.is("DecayEntity")));
    v.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    v.into_iter().map(|d| d.1).collect()
}
