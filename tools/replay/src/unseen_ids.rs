//! Ids vanilla gave the tunnel dwellers no client saw. `NPCSpawner.LateSpawn` waits for the navmesh
//! build (wall clock), so they often spawn inside a window. The tap's `spawn` record names each
//! dweller's uid but no pose, so ours spawns none and only passes over their ids
//! (rsf-server `entity::id_pins` `taken_ids`). So do the mods of scientists no client saw.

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

const EQUIP: &str = "ScientistNPC.EquipWeapon";
/// Longest EquipWeapon call: its record is written at the end, its mod's `spawn` inside.
const EQUIP_SPAN: f64 = 0.005;

/// The `(first uid, count)` of each mod an unseen scientist's `EquipWeapon` made: the item, then its held
/// entity, the last spawn before the call's end. None in captures without the site (RandTap).
pub fn scientist_mods(world: &[Value], spawns: &[Spawn], rand: &[crate::draws::Rec], origin: f64) -> Vec<(u64, u64)> {
    let seen: HashSet<u64> = world.iter().filter_map(|p| p["uid"].as_u64()).collect();
    rand.iter()
        .filter(|r| r.site == EQUIP && r.t >= origin && r.ent.is_some_and(|e| !seen.contains(&e)))
        .filter_map(|r| spawns.iter().rfind(|s| !s.load && s.t <= r.t && r.t - s.t < EQUIP_SPAN))
        .map(|s| (s.uid - 1, 2))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unseen_scientists_mod_takes_two_ids() {
        let sp = |t: f64, uid: u64| Spawn { t, uid, prefab: 1, load: false, pop: None };
        let equip = |t: f64, ent: u64| -> crate::draws::Rec {
            serde_json::from_value(serde_json::json!({ "t": t, "site": EQUIP, "s0": [1, 2, 3, 4], "s1": [2, 3, 4, 5], "ent": ent })).unwrap()
        };
        let spawns = [sp(11.0, 206), sp(11.0004, 208), sp(11.0010, 210)];
        let rand = [equip(9.0, 100), equip(11.0002, 101), equip(11.0006, 102), equip(11.0012, 103)];
        let seen = [serde_json::json!({ "uid": 102 })];
        assert_eq!(scientist_mods(&seen, &spawns, &rand, 10.0), [(205, 2), (209, 2)]);
    }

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
