//! Ids vanilla gave the tunnel dwellers no client saw. `NPCSpawner.LateSpawn` waits for the navmesh
//! build (wall clock), so they often spawn inside a window. The tap's `spawn` record names each
//! dweller's uid but no pose, so ours spawns none and only passes over their ids
//! (rsf-server `entity::id_pins` `taken_ids`).

use std::collections::HashSet;

use capdiff::names::Names;
use capdiff::session::Spawn;
use serde_json::Value;

const DWELLER: &str = "assets/rust.ai/agents/npcplayer/humannpc/tunneldweller/npc_tunneldweller.prefab";

/// `(first uid, count)` per unseen in-window dweller. One takes its own id, then its containers',
/// items' and held entities', all in its spawn: the smallest step between two dwellers of the
/// window. None when a lone dweller leaves that unknown.
pub fn taken(world: &[Value], spawns: &[Spawn], origin: f64, uid_base: u64, names: &Names) -> Vec<(u64, u64)> {
    let mut uids: Vec<u64> =
        spawns.iter().filter(|s| !s.load && s.uid > uid_base && s.t >= origin && names.get(s.prefab) == DWELLER).map(|s| s.uid).collect();
    uids.sort_unstable();
    let Some(step) = uids.windows(2).map(|w| w[1] - w[0]).min() else { return Vec::new() };
    let seen: HashSet<u64> = world.iter().filter_map(|p| p["uid"].as_u64()).collect();
    uids.into_iter().filter(|u| !seen.contains(u)).map(|u| (u, step)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_unseen_dweller_takes_the_smallest_step() {
        let names = Names::from_pairs([(1, DWELLER.into()), (2, "assets/prefabs/weapons/m92/m92.entity.prefab".into())]);
        let sp = |t: f64, uid: u64, prefab: u32| Spawn { t, uid, prefab, load: false, pop: None };
        let spawns = [sp(9.0, 90, 1), sp(11.0, 103, 1), sp(11.0, 108, 2), sp(11.0, 113, 1), sp(11.0, 134, 1), sp(11.0, 144, 1)];
        let seen = [serde_json::json!({ "uid": 134 })];
        assert_eq!(taken(&seen, &spawns, 10.0, 100, &names), [(103, 10), (113, 10), (144, 10)]);
        assert!(taken(&[], &spawns[..2], 10.0, 100, &names).is_empty(), "a lone dweller");
    }
}
