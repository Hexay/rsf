//! A recording's unseen group spawn (tools/replay group_spawns.rs: the tunnel stations'
//! workcarts): vanilla's uid at vanilla's time, placed as its group's next spawn. No record has
//! the pose; a `WorkCartSpawner` fills both its points, so only which uid took which is unpinned.

use bevy_ecs::prelude::*;

use super::SpawnGroups;
use crate::entity::NetId;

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
