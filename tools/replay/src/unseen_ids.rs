//! Ids vanilla gave the tunnel dwellers and spawn group scientists no client saw. `NPCSpawner.LateSpawn` waits for the
//! navmesh build (wall clock), so they often spawn inside a window. The tap's `spawn` record names each
//! dweller's uid but no pose, so ours spawns none and only passes over their ids
//! (rsf-server `entity::id_pins` `taken_ids`). So do the mods of scientists no client saw.

use std::collections::HashSet;

use capdiff::names::Names;
use capdiff::session::Spawn;
use serde_json::Value;

const DWELLER: &str = "assets/rust.ai/agents/npcplayer/humannpc/tunneldweller/npc_tunneldweller.prefab";
const UNDERWATER: &str = "assets/rust.ai/agents/npcplayer/humannpc/underwaterdweller/npc_underwaterdweller.prefab";

/// Spawn groups' scientists: a junk pile's and a monument's respawn inside a window too.
const ROAMING: &str = "assets/rust.ai/agents/npcplayer/humannpc/scientist/scientistnpc_roamtethered.prefab";
const JUNKPILE: &str = "assets/rust.ai/agents/npcplayer/humannpc/scientist/scientistnpc_junkpile_pistol.prefab";

/// Longest gap between two dwellers one `SpawnInitial` round makes back to back.
const BURST: f64 = 0.005;

/// `(first uid, count)` per unseen in-window dweller. One takes its own id, then its containers',
/// items' and held entities', all in its spawn: the smallest step from one of its kind to the next
/// dweller of the same burst, anywhere in the capture. None for a kind that always spawns alone.
pub fn taken(world: &[Value], spawns: &[Spawn], origin: f64, uid_base: u64, names: &Names) -> Vec<(u64, u64)> {
    let dweller = |s: &&Spawn| !s.load && [DWELLER, UNDERWATER, ROAMING, JUNKPILE].contains(&names.get(s.prefab).as_str());
    let mut all: Vec<&Spawn> = spawns.iter().filter(dweller).collect();
    all.sort_unstable_by_key(|s| s.uid);
    let step = |prefab: u32| {
        all.windows(2).filter(|w| w[0].prefab == prefab && (w[1].t - w[0].t).abs() < BURST).map(|w| w[1].uid - w[0].uid).min()
    };
    let seen: HashSet<u64> = world.iter().filter_map(|p| p["uid"].as_u64()).collect();
    all.iter()
        .filter(|s| s.uid > uid_base && s.t >= origin && !seen.contains(&s.uid))
        .filter_map(|s| Some((s.uid, step(s.prefab)?)))
        .collect()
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
        let equip = |t: f64, ent: u64| crate::draws::Rec { t, site: EQUIP.into(), depth: 0, s0: [1, 2, 3, 4], s1: [2, 3, 4, 5], ent: Some(ent), tag: ent };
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

    #[test]
    fn unseen_scientists_take_their_kinds_ids() {
        let names = Names::from_pairs([(1, ROAMING.into()), (2, JUNKPILE.into()), (3, "assets/prefabs/weapons/mp5/mp5.entity.prefab".into())]);
        let sp = |t: f64, uid: u64, prefab: u32| Spawn { t, uid, prefab, load: false, pop: None };
        let spawns = [sp(1.0, 20, 2), sp(1.0, 34, 2), sp(11.0, 101, 1), sp(11.0, 106, 3), sp(11.0, 111, 1), sp(12.0, 130, 2)];
        assert_eq!(taken(&[], &spawns, 10.0, 100, &names), [(101, 10), (111, 10), (130, 14)]);
    }

    #[test]
    fn an_underwater_dweller_among_them_takes_its_own_ids() {
        let names = Names::from_pairs([(1, DWELLER.into()), (3, UNDERWATER.into())]);
        let sp = |t: f64, uid: u64, prefab: u32| Spawn { t, uid, prefab, load: false, pop: None };
        let spawns = [sp(11.0, 103, 1), sp(11.0, 113, 1), sp(11.0, 123, 3), sp(11.0003, 134, 1), sp(12.0, 175, 3), sp(14.0, 196, 1)];
        assert_eq!(taken(&[], &spawns, 10.0, 100, &names), [(103, 10), (113, 10), (123, 11), (134, 10), (175, 11), (196, 10)]);
    }
}
