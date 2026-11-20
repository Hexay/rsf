//! Vector state paths of a vehicle spawner (`crate::watch::Field`): its prefab constants, read-only.

use bevy_ecs::prelude::*;

use crate::probe::V;
use crate::truth::vehicle_spawners::SpawnerDef;
use crate::watch::Field;

fn read(w: &World, e: Entity, f: fn(&SpawnerDef) -> V) -> Option<V> {
    super::def(w, e).map(|d| f(&d))
}

crate::probe::inventory::submit! {
    Field { path: "spawnNudgeRadius", read: |w, e| read(w, e, |d| V::F32(d.spawn_nudge_radius)), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "cleanupRadius", read: |w, e| read(w, e, |d| V::F32(d.cleanup_radius)), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "occupyRadius", read: |w, e| read(w, e, |d| V::F32(d.occupy_radius)), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "safeRadius", read: |w, e| read(w, e, |d| V::F32(d.safe_radius)), set: None }
}

crate::probe::inventory::submit! {
    Field { path: "spawnerType", read: |w, e| read(w, e, |d| V::Int(d.kind as i64)), set: None }
}
