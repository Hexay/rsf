//! `BaseProjectile` fields by vanilla name (crate::vector): the magazine's state, and the prefab's
//! damage/distance scales (read only: a vector's pre must hold the prefab's value).

use crate::probe::{V, inventory};
use crate::truth::projectile::WeaponFields;

use super::magazine::{Magazine, weapon_fields};
use super::reload::ReloadState;

crate::part_fields!(Magazine {
    "primaryMagazine.capacity" => |h| h.capacity;
    "primaryMagazine.contents" => |h| h.contents;
});

crate::part_fields!(ReloadState {
    "modsChangedInitialized" => |s| s.mods_hooked;
    "stringHoldTimeStart" => |s| s.string_hold_time_start;
    "movementPenalty" => |s| s.movement_penalty;
});

fn scale(w: &bevy_ecs::world::World, e: bevy_ecs::entity::Entity, f: fn(&WeaponFields) -> f32) -> Option<V> {
    weapon_fields(w, e).map(|p| V::F32(f(&p)))
}

inventory::submit! {
    crate::watch::Field { path: "damageScale", read: |w, e| scale(w, e, |p| p.damage_scale), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "distanceScale", read: |w, e| scale(w, e, |p| p.distance_scale), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "farDamageScale", read: |w, e| scale(w, e, |p| p.far_damage_scale), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "farDistanceScale", read: |w, e| scale(w, e, |p| p.far_distance_scale), set: None }
}
