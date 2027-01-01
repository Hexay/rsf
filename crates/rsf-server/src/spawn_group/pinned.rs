//! A recording's unseen group spawn (tools/replay group_spawns.rs: the tunnel stations'
//! workcarts): vanilla's uid at vanilla's time, placed as its group's next spawn. No record has
//! the pose; a `WorkCartSpawner` fills both its points, so only which uid took which is unpinned.

use bevy_ecs::prelude::*;

use super::SpawnGroups;
use crate::entity::NetId;
use crate::truth::Prefabs;

/// Group spawns placed at vanilla's recorded pose, at boot (unsaved, from their snapshot:
/// `populate::pin_live`) and in the window ([`spawn_at`]): junkyard_1's ShredableSpawner trucks
/// and CraneSpawner crane. Neither is seedable: `forceInitialSpawn` ran before the window, and its
/// SpawnRepeating runs on a LocalClock rolled then and never saved.
const POSED: &[&str] = &[
    "assets/content/vehicles/crane_magnet/shreddable_pickuptruck.prefab",
    "assets/content/vehicles/crane_magnet/magnetcrane.entity.prefab",
    // where the recording's CreateEntity probe has the pose; else tools/replay group_spawns.rs
    "assets/content/vehicles/trains/workcart/workcart.entity.prefab",
];

pub fn posed(world: &World, prefab: u32) -> bool {
    let prefabs = world.resource::<Prefabs>();
    POSED.iter().any(|p| prefabs.id_of(p) == Some(prefab))
}

/// port: SpawnGroup.Spawn(int) of a pinned in-window spawn at its recorded pose (`pos`, euler
/// `rot`): created fresh with uid `uid`, unsaved as its group's `shouldBlockSpawnedEntitySaving`,
/// then a member of the group ([`super::members::adopt`]).
#[crate::probe::hit]
pub fn spawn_at(world: &mut World, prefab: u32, uid: u64, pos: crate::math::Vec3, rot: crate::math::Vec3) -> bool {
    let unsaved = world.get_resource::<SpawnGroups>().is_some_and(|s| s.live.iter().any(|l| l.def.block_saving && l.def.prefabs.iter().any(|p| p.0 == Some(prefab))));
    let Some(e) = super::create::create_in_as(world, Some(NetId(uid)), prefab, pos, crate::spawn::quat::Quat::euler(rot), unsaved, None) else {
        return false;
    };
    if super::members::adopt(world, e, prefab, pos) {
        let point = world.get::<super::members::Instance>(e).map(|i| world.resource::<SpawnGroups>().live[i.group].def.points[i.point].position);
        if let Some(at) = point {
            super::jungle::post_spawn_process(world, e, at);
        }
    } else {
        tracing::warn!(target: "rsf_server::spawn_group", "pinned spawn {uid}: no group of prefab {prefab} has room");
    }
    true
}

/// port: GenericSpawnPoint.ObjectSpawned of an in-window spawn a pin placed (a monument's door barricades).
#[crate::probe::hit]
pub fn object_spawned(world: &mut World, uid: u64, prefab: u32, pos: crate::math::Vec3) {
    let Some(e) = world.resource::<crate::entity::NetIndex>().0.get(&NetId(uid)).copied() else { return };
    if world.get::<super::members::Instance>(e).is_some() {
        return;
    }
    if let Some(fx) = super::members::adopt_with_effect(world, e, prefab, pos) {
        super::spawn::object_spawned_effect(world, e, &fx);
    }
}

/// port: SpawnGroup.Spawn(int) of a pinned spawn: the first registered, active group (SpawnHandler's
/// `$handlerIndex` walk) of `prefab` with room places it at a free point with uid `uid`.
#[crate::probe::hit]
pub fn spawn(world: &mut World, prefab: u32, uid: u64) -> bool {
    let Some(s) = world.get_resource::<SpawnGroups>() else { return false };
    let mut groups: Vec<(i64, usize)> = s
        .live
        .iter()
        .enumerate()
        .filter(|(_, l)| l.def.registered && l.def.active && (l.spawned.len() as i32) < l.def.max_population)
        .filter(|(_, l)| l.def.prefabs.iter().any(|&(p, _)| p == Some(prefab)))
        .map(|(i, l)| (l.def.handler_index.unwrap_or(i64::MAX), i))
        .collect();
    groups.sort_unstable();
    let Some(&(_, i)) = groups.first() else {
        tracing::debug!(target: "rsf_server::spawn_group", "pinned spawn {uid}: no group of prefab {prefab} has room");
        return false;
    };
    let g = s.live[i].def.clone();
    let placed = super::spawn::spawn_one(world, i, &g, prefab, Some(NetId(uid))).is_some();
    tracing::debug!(target: "rsf_server::spawn_group", "pinned spawn {uid} in group {i} ({}): {placed}", g.place);
    placed
}
