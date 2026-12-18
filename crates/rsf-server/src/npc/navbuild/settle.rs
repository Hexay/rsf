//! `BaseVehicle`'s navmesh settle rebuilds: a vehicle that moved more than 1 m starts
//! `InvokeRepeating(CheckNavmeshSettled, 1, 0.25)`; once it has not moved for 1 s it rebuilds its
//! old bounds, then its new ones. TransformChanged runs from `NetworkPositionTick`
//! (`entity::position_net`; a physics body's, e.g. a boat's: `item_physics::net_position`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rsf_nav::build::params::Bounds;

use super::hooks::world_bounds;
use super::queue::rebuild_tiles_in_bounds;
use crate::determinism::start::time;
use crate::entity::Transform;
use crate::entity::invoke_handler::{cancel_invoke, invoke_randomized};
use crate::math::Vec3;
use crate::probe::{V, inventory};

pub const CHECK: &str = "BaseVehicle.CheckNavmeshSettled";

struct Settle {
    last_position: Vec3,
    moved_at: f32,
    bounds: Bounds,
    pending: bool,
}

/// Per live vehicle: `lastPosition`, `lastNavmeshMoveTime`, `lastNavmeshBuildBounds`,
/// `navmeshRebuildPending`.
#[derive(Resource, Default)]
pub struct Settles(HashMap<Entity, Settle>);

impl Settles {
    pub fn remove(&mut self, e: &Entity) {
        self.0.remove(e);
    }
}

fn read(w: &World, e: Entity, f: impl Fn(&Settle) -> V) -> Option<V> {
    w.get_resource::<Settles>()?.0.get(&e).map(f)
}

/// A vector's pre-state: tracks `e` first when it is a BaseVehicle (`ServerInit`'s state).
fn set(w: &mut World, e: Entity, f: impl FnOnce(&mut Settle)) -> Result<(), String> {
    if !super::hooks::is_any(w, e, &["BaseVehicle"]) {
        return Err("not a BaseVehicle".into());
    }
    let (pos, now, bounds) = (w.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position), time(w), world_bounds(w, e).unwrap_or_default());
    let mut s = w.get_resource_or_insert_with(Settles::default);
    f(s.0.entry(e).or_insert(Settle { last_position: pos, moved_at: now, bounds, pending: false }));
    Ok(())
}

inventory::submit! {
    crate::watch::Field {
        path: "lastPosition",
        // Parachute.lastPosition hides BaseVehicle's: a vector's `lastPosition` there is Parachute's
        read: |w, e| (!crate::vehicle::parachute::is(w, e)).then(|| read(w, e, |s| V::from(s.last_position))).flatten(),
        set: Some(|w, e, v| {
            let p = <rsf_physics::Vec3 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            set(w, e, |s| s.last_position = p.into())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "lastNavmeshMoveTime",
        read: |w, e| read(w, e, |s| V::F32(s.moved_at)),
        set: Some(|w, e, v| {
            let t = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
            set(w, e, |s| s.moved_at = t)
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "navmeshRebuildPending",
        read: |w, e| read(w, e, |s| V::Bool(s.pending)),
        set: Some(|w, e, v| {
            let p = v.as_bool().ok_or("not a bool")?;
            set(w, e, |s| s.pending = p)
        }),
    }
}

/// port: BaseVehicle.ServerInit's navmesh fields
#[crate::probe::hit]
pub fn server_init(world: &mut DeferredWorld, e: Entity, bounds: Bounds) {
    let (Some(tf), now) = (world.get::<Transform>(e).copied(), time(world)) else { return };
    if let Some(mut s) = world.get_resource_mut::<Settles>() {
        s.0.insert(e, Settle { last_position: tf.position, moved_at: now, bounds, pending: false });
    }
}

/// BaseVehicle.ServerInit's navmesh fields for a vehicle no rebuild request tracked (no
/// NavRequests, or no bounds yet at its spawn hook).
pub fn vehicle_server_init(world: &mut World, e: Entity) {
    if world.get_resource::<Settles>().is_none_or(|s| s.0.contains_key(&e)) {
        return;
    }
    let b = world_bounds(world, e).unwrap_or_default();
    server_init(&mut DeferredWorld::from(world), e, b);
}

/// The save's vehicles (their `ServerInit` ran before the prefab table loaded).
pub fn restored(world: &mut World) {
    let mut q = world.query_filtered::<Entity, With<crate::entity::Networkable>>();
    let all: Vec<Entity> = q.iter(world).collect();
    let mut dw = DeferredWorld::from(&mut *world);
    for e in all {
        if super::hooks::is_any(&dw, e, &["BaseVehicle"]) && let Some(b) = world_bounds(&dw, e) {
            server_init(&mut dw, e, b);
        }
    }
}

/// port: BaseVehicle.TransformChanged — after `BaseEntity.TransformChanged` (`position_net`),
/// for a tracked vehicle (`AI.useUnityNavmesh` off).
#[crate::probe::hit]
pub fn transform_changed(world: &mut World, e: Entity) {
    let now = time(world);
    let Some(p) = world.get::<Transform>(e).map(|t| t.position) else { return };
    let Some(mut s) = world.get_resource_mut::<Settles>() else { return };
    let Some(v) = s.0.get_mut(&e) else { return };
    if crate::math::unity::distance_v(v.last_position.into(), p.into()) <= 1.0 {
        return;
    }
    v.last_position = p;
    v.moved_at = now;
    if std::mem::replace(&mut v.pending, true) {
        return;
    }
    invoke_randomized(world, e, CHECK, 1.0, 0.25, 0.0);
}

/// port: BaseVehicle.CheckNavmeshSettled
#[crate::probe::hit]
pub fn check_navmesh_settled(world: &mut World, e: Entity) {
    let now = time(world);
    let settled = world.get_resource_mut::<Settles>().and_then(|mut s| {
        let v = s.0.get_mut(&e)?;
        let settled = now - v.moved_at >= 1.0;
        v.pending &= !settled;
        Some(settled)
    });
    if settled == Some(true) {
        cancel_invoke(world, e, CHECK);
        rebuild_tile(world, e);
    }
}

/// port: BaseVehicle.RebuildTile
#[crate::probe::hit]
fn rebuild_tile(world: &mut World, e: Entity) {
    let Some(new) = world_bounds(world, e) else { return };
    let Some(old) = world.get_resource_mut::<Settles>().and_then(|mut s| {
        Some(std::mem::replace(&mut s.0.get_mut(&e)?.bounds, new))
    }) else {
        return;
    };
    let mut dw = DeferredWorld::from(&mut *world);
    rebuild_tiles_in_bounds(&mut dw, old);
    rebuild_tiles_in_bounds(&mut dw, new);
    super::flush(world);
}
