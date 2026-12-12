//! `MonumentBlocker`'s auto-saved sync var `HealthSync` (weaver id 0, f32): set from health at
//! `ServerInit`, so a fresh blocker queues its `PackedSyncVar` send. Decay: `determinism::start`
//! TABLE (cadence), `clocks::queues::decay_tick` (grace timer). Not ported: `OnHealthChanged`'s
//! HealthSync, `UpdateStage`, `RebuildNavigation`.

use std::ops::Range;

use bevy_ecs::prelude::*;

use crate::entity::{Networkable, sync_vars};
use crate::truth::Prefabs;

const HEALTH_SYNC: u8 = 0;

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

fn is_blocker(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("MonumentBlocker"))
}

/// `HealthSync`'s value; `None` off a blocker or without its bytes.
pub fn health_sync(world: &World, e: Entity) -> Option<f32> {
    let b = sync_vars::bytes(world, e)?.get(0..4)?;
    Some(f32::from_le_bytes(b.try_into().ok()?))
}

/// `HealthSync`'s weaver setter from `old`: unchanged (`IsSyncVarEqual`) or the value and `QueueSyncVar`.
fn set_health_sync(world: &mut World, e: Entity, old: f32, v: f32) {
    let Some(mut rec) = world.get_mut::<crate::entity::saved::Restored>(e) else { return };
    let Some(base) = rec.0.base_entity.as_deref_mut() else { return };
    let b = base.sync_vars.get_or_insert_with(|| vec![0; 4]);
    if b.len() < 4 {
        b.resize(4, 0);
    }
    // float.Equals: NaN equals NaN
    if old == v || (old.is_nan() && v.is_nan()) {
        return;
    }
    b[0..4].copy_from_slice(&v.to_le_bytes());
    sync_vars::queue(world, e, HEALTH_SYNC, layout);
}

/// port: MonumentBlocker.ServerInit — `HealthSync = health` (the decay invoke: see the module doc).
#[crate::probe::hit(vector = server_init_vector)]
pub fn server_init(world: &mut World, e: Entity) {
    if is_blocker(world, e) {
        let health = world.get::<crate::gather::resource::Resource>(e).map_or(0.0, |r| r.health);
        // gotcha: SaveRestore runs Spawn before Load, so even a loaded blocker's var is still the
        // fresh object's 0 here: every blocker queues its send
        set_health_sync(world, e, 0.0, health);
    }
}

/// [`server_init`] after its `base.ServerInit` on `this` (`ResourceEntity`'s full health): the
/// captures are fresh spawns over the bench's mid-ServerInit save.
fn server_init_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::{Cx, FromProbe};
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    crate::gather::resource::server_init(world, e);
    server_init(world, e);
    Ok(None)
}

fn write_health_sync(w: &mut World, e: Entity, v: &crate::vector::Json) -> Result<(), String> {
    let x = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    let mut rec = w.get_mut::<crate::entity::saved::Restored>(e).ok_or("no record")?;
    let base = rec.0.base_entity.as_deref_mut().ok_or("no baseEntity")?;
    let b = base.sync_vars.get_or_insert_with(|| vec![0; 4]);
    b.resize(b.len().max(4), 0);
    b[0..4].copy_from_slice(&x.to_le_bytes());
    Ok(())
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "__sync_HealthSync",
        read: |w, e| is_blocker(w, e).then(|| crate::probe::V::F32(health_sync(w, e).unwrap_or(0.0))),
        set: Some(write_health_sync),
    }
}
