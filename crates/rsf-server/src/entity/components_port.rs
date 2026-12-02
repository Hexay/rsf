//! A prefab's `EntityComponentBase`s and `IOnParentSpawning`s, from prefabcomps.json
//! (`truth::prefab_comps`; prefab-nested children only).

use bevy_ecs::prelude::*;

use super::Networkable;
use crate::truth::Prefabs;
use crate::truth::prefab_comps::Comp;
use crate::truth::trains::TrainTracks;
use crate::vehicle::engine::{train_signal::TrackUser, train_track};

/// port: BaseEntity.get_Components() — `GetComponentsInChildren(includeInactive: true)` order;
/// empty without prefabcomps.json.
#[crate::probe::hit]
pub fn components(world: &World, e: Entity) -> &[Comp] {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return &[] };
    world.resource::<Prefabs>().comps.get(prefab).map_or(&[], |c| c.entity_components.as_slice())
}

/// port: OnParentSpawningEx.BroadcastOnParentSpawning(GameObject) — the prefab's active
/// `IOnParentSpawning`s in hierarchy order: the root's own `BaseEntity.OnParentSpawning` returns
/// (`net` is set); nested entities spawn from children.json in `children::spawn_for_group`/`spawn_for`
/// (call this after them); `HittableByTrains` registers on a track.
#[crate::probe::hit]
pub fn broadcast_on_parent_spawning(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let hittable = world.resource::<Prefabs>().comps.get(prefab).is_some_and(|c| c.on_parent_spawning().any(|c| c.type_name == "HittableByTrains"));
    if hittable {
        hittable_by_trains_on_parent_spawning(world, e);
    }
}

/// port: HittableByTrains.OnParentSpawning — a track within 5 m makes it a track user
/// (`RegisterTrackUser`; `TrainSignal.HasOccupant` sees it). Its components all sit on the root.
#[crate::probe::hit]
fn hittable_by_trains_on_parent_spawning(world: &mut World, e: Entity) {
    let Some(tracks) = world.get_resource::<TrainTracks>() else { return };
    let pos = super::bounds::world_frame(world, e).0;
    if let Some((spline, dist)) = train_track::find_track_near(tracks, pos, 5.0) {
        world.entity_mut(e).insert(TrackUser { spline, dist });
    }
}
