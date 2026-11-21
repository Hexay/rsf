//! The event entities' `CreateMapMarker`s and the hackable crate's marker kill. Breadth pass:
//! unwired; a `mapMarkerInstance` is the caller's `Option<Entity>` slot, the prefab the type's
//! `mapMarkerEntityPrefab` (truth raw fields).

use bevy_ecs::prelude::*;

use crate::base::flags::RESERVED4;
use crate::children::parenting::set_parent;
use crate::entity::flags_port::{FlagsUpdateMode, start_set_flags};
use crate::math::Vec3;

fn marker_prefab(world: &World, e: Entity) -> Option<String> {
    super::raw_field(world, e, "mapMarkerEntityPrefab").and_then(|v| v.as_str().map(str::to_owned)).filter(|s| !s.is_empty())
}

/// `if ((bool)mapMarkerInstance) mapMarkerInstance.Kill();`
fn kill_marker(world: &mut World, instance: &mut Option<Entity>) {
    if let Some(m) = instance.filter(|&m| world.get_entity(m).is_ok()) {
        crate::entity::kill::kill(world, m);
    }
}

fn position(world: &World, e: Entity) -> Vec3 {
    world.get::<crate::entity::Transform>(e).map_or(Vec3::ZERO, |t| t.position)
}

/// CreateEntity at the origin, `SetParent(owner)` (worldPositionStays false), then `Spawn`.
fn parent_then_spawn(world: &mut World, owner: Entity, path: &str) -> Option<Entity> {
    super::spawn_with(world, path, Vec3::ZERO, |w, m| set_parent(w, m, Some(owner), 0, false, false))
}

/// port: CargoShip.CreateMapMarker — spawned, then parented.
#[crate::probe::hit]
pub fn cargo_ship_create_map_marker(world: &mut World, e: Entity, instance: &mut Option<Entity>) {
    kill_marker(world, instance);
    let Some(path) = marker_prefab(world, e) else { return };
    let m = super::spawn(world, &path, Vec3::ZERO);
    if let Some(m) = m {
        set_parent(world, m, Some(e), 0, false, false);
    }
    *instance = m;
}

/// port: CH47Helicopter.CreateMapMarker — spawned, then parented.
#[crate::probe::hit]
pub fn ch47_create_map_marker(world: &mut World, e: Entity, instance: &mut Option<Entity>) {
    kill_marker(world, instance);
    let Some(path) = marker_prefab(world, e) else { return };
    let m = super::spawn(world, &path, Vec3::ZERO);
    if let Some(m) = m {
        set_parent(world, m, Some(e), 0, false, false);
    }
    *instance = m;
}

/// port: PatrolHelicopter.CreateMapMarker — parented, then spawned.
#[crate::probe::hit]
pub fn patrol_heli_create_map_marker(world: &mut World, e: Entity, instance: &mut Option<Entity>) {
    kill_marker(world, instance);
    let Some(path) = marker_prefab(world, e) else { return };
    *instance = parent_then_spawn(world, e, &path);
}

/// port: CH47Helicopter.ServerInit — `rigidBody.isKinematic = false`, base ServerInit, the marker.
#[crate::probe::hit]
pub fn ch47_server_init(world: &mut World, e: Entity, instance: &mut Option<Entity>) {
    // TODO(exact): rigidBody.isKinematic = false and base.ServerInit (BaseHelicopter) have no state here
    ch47_create_map_marker(world, e, instance);
}

/// port: HackableLockedCrate.CreateMapMarker — at the crate, parented (local zero) when
/// `shouldParent`, spawned, then `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn hackable_create_map_marker(world: &mut World, e: Entity, instance: &mut Option<Entity>, _duration_minutes: f32) {
    let Some(path) = marker_prefab(world, e) else { return };
    kill_marker(world, instance);
    let should_parent = super::raw_field(world, e, "shouldParent").and_then(|v| v.as_bool()).unwrap_or(false);
    let at = position(world, e);
    let m = super::spawn_with(world, &path, at, |w, m| {
        if should_parent {
            set_parent(w, m, Some(e), 0, false, false);
            // TODO(exact): `transform.localPosition = Vector3.zero` after SetParent
        }
    });
    if let Some(m) = m {
        world.entity_mut(m).insert(crate::entity::NetworkDirty);
    }
    *instance = m;
}

/// port: HackableLockedCrate.OnItemAddedOrRemoved — a removal with a live marker kills it and
/// sets Reserved4 (Local); then the base (StorageContainer) handler.
#[crate::probe::hit]
pub fn hackable_on_item_added_or_removed(world: &mut World, e: Entity, instance: &mut Option<Entity>, added: bool) {
    if !added && let Some(m) = instance.filter(|&m| world.get_entity(m).is_ok()) {
        crate::entity::kill::kill(world, m);
        let scope = start_set_flags(world, e, FlagsUpdateMode::Local);
        scope.set(world, RESERVED4, true, false);
        scope.dispose(world);
    }
    // TODO(exact): base.OnItemAddedOrRemoved (StorageContainer) is not ported
}
