//! Ids vanilla gave the tunnel dwellers and spawn group scientists no client saw. `NPCSpawner.LateSpawn` waits for the
//! navmesh build (wall clock), so they often spawn inside a window. The tap's `spawn` record names each one's uid but no
//! pose, so ours spawns none and only passes over their ids (rsf-server `entity::id_pins` `unseen_npcs`, which counts
//! them from the loadouts). So do the mods of scientists no client saw (`taken_ids`).

use std::collections::HashSet;

use capdiff::names::Names;
use capdiff::session::Spawn;
use serde_json::Value;

const NPCS: [&str; 4] = [
    "assets/rust.ai/agents/npcplayer/humannpc/tunneldweller/npc_tunneldweller.prefab",
    "assets/rust.ai/agents/npcplayer/humannpc/underwaterdweller/npc_underwaterdweller.prefab",
    "assets/rust.ai/agents/npcplayer/humannpc/scientist/scientistnpc_roamtethered.prefab",
    "assets/rust.ai/agents/npcplayer/humannpc/scientist/scientistnpc_junkpile_pistol.prefab",
];
/// The held entity of the kit a scientist in the jungle is given after its own, with a `spawn` record of its own.
const JUNGLE_TOOL: &str = "assets/prefabs/tools/outbreaksprayer/outbreak_sprayer.entity.prefab";

/// `(uid, prefab)` per unseen in-window NPC, and per jungle tool given to one: the NPC last spawned before it.
pub fn npcs(world: &[Value], spawns: &[Spawn], origin: f64, uid_base: u64, names: &Names) -> Vec<(u64, u32)> {
    let tool = |s: &Spawn| names.get(s.prefab) == JUNGLE_TOOL;
    let mut all: Vec<&Spawn> = spawns.iter().filter(|s| !s.load && (tool(s) || NPCS.contains(&names.get(s.prefab).as_str()))).collect();
    all.sort_unstable_by_key(|s| s.uid);
    let seen: HashSet<u64> = world.iter().filter_map(|p| p["uid"].as_u64()).collect();
    let mut unseen = false;
    all.retain(|s| {
        if !tool(s) {
            unseen = s.uid > uid_base && s.t >= origin && !seen.contains(&s.uid);
        }
        unseen
    });
    all.iter().map(|s| (s.uid, s.prefab)).collect()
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

    /// 24172 as in accept-shop-v5, 28572 and its tool as in accept-everyday-v2.
    #[test]
    fn the_windows_unseen_npcs_and_their_jungle_tools_are_named() {
        let names = Names::from_pairs([(1, NPCS[0].into()), (2, NPCS[3].into()), (3, JUNGLE_TOOL.into()), (4, "assets/prefabs/weapons/m92/m92.entity.prefab".into())]);
        let sp = |t: f64, uid: u64, prefab: u32| Spawn { t, uid, prefab, load: false, pop: None };
        let spawns = [
            sp(9.0, 90, 2), sp(9.0, 105, 3),
            sp(11.0, 24172, 1), sp(11.0, 24177, 4),
            sp(12.0, 28572, 2), sp(12.0, 28587, 3),
            sp(13.0, 28700, 2), sp(13.0, 28715, 3),
        ];
        let seen = [serde_json::json!({ "uid": 28700 })];
        assert_eq!(npcs(&seen, &spawns, 10.0, 80, &names), [(24172, 1), (28572, 2), (28587, 3)]);
    }
}
