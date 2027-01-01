//! Vanilla's Gen2 animals spawned in the window where no client saw them: SpawnHandler's
//! population tick (`SpawnTick` → `SpawnRepeating` → `SpawnPopulationBase.Fill`, every
//! `spawn.tick_populations` s) refills bears, boars, wolves … far from the bots. The fill's
//! `SpawnDistribution` sampling and terrain filters are no RandTap site and ours runs no population
//! under pins, so the spawn is pinned: uid, prefab and time from the tap's `spawn` record, the pose
//! from HerdTap's `gen2_state` entry the animal's `Spawn` writes (`WaitForNavmesh`) in the same call.
//! Without the pin its uid, brain and bites are missing (herd2-savepose-r3 bear 26161 on sheep 12683).

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use capdiff::session::Spawn;
use serde_json::Value;

use crate::clock_ticks::Rec;
use crate::world::WorldPin;

/// The `gen2_state` entry precedes the tap's `Spawn` postfix in the same call.
const SAME_CALL: f64 = 0.01;
const AGENTS: &str = "assets/rust.ai/agents/";

fn floats(a: [u32; 3]) -> [f32; 3] {
    a.map(f32::from_bits)
}

/// The unseen in-window animal spawns (uid past `uid_base`, at or after `origin`) as world pins,
/// `at` on the pins' clock.
pub fn pins(world: &[Value], spawns: &[Spawn], clocks: &[Rec], origin: f64, uid_base: u64, names: &Names) -> Vec<WorldPin> {
    let known: HashSet<u64> = world.iter().filter_map(|p| p["uid"].as_u64()).collect();
    let mut first: HashMap<u64, &Rec> = HashMap::new();
    for r in clocks.iter().filter(|r| r.clock == "gen2_state") {
        if let Some(e) = r.ent {
            first.entry(e).and_modify(|f| if r.t < f.t { *f = r }).or_insert(r);
        }
    }
    let mut out = Vec::new();
    for s in spawns.iter().filter(|s| !s.load && s.uid > uid_base && s.t >= origin && !known.contains(&s.uid)) {
        let path = names.get(s.prefab);
        if !path.starts_with(AGENTS) {
            continue;
        }
        let Some((pos, rot)) = first.get(&s.uid).filter(|r| (r.t - s.t).abs() < SAME_CALL).and_then(|r| Some((r.pos?, r.rot?))) else {
            continue;
        };
        out.push(WorldPin {
            uid: s.uid,
            prefab: s.prefab,
            path,
            pos: floats(pos),
            rot: floats(rot),
            at: Some(s.t - origin),
            sink: None,
            sink_group: Vec::new(),
            sunk: false,
            unsaved: false,
            snapshot: String::new(),
            children: Vec::new(),
            population: s.pop,
            group_spawn: false,
        });
    }
    out
}

/// The Gen2 animals alive at the window's start yet in no save and no other pin (pop-spawned
/// before the window, unsaved, never client-seen): each start-mark `gen2_state` row's prefab and
/// pose, as a boot-time world pin.
pub fn pre_window(world: &[Value], saved: &HashSet<u64>, clocks: &[Rec], origin: f64, names: &Names) -> Vec<WorldPin> {
    let known: HashSet<u64> = world.iter().filter_map(|p| p["uid"].as_u64()).collect();
    let mark = start_marks(clocks, origin);
    let mut out: Vec<WorldPin> = mark
        .into_iter()
        .filter(|(e, _)| !saved.contains(e) && !known.contains(e))
        .filter_map(|(uid, r)| {
            let prefab = r.prefab?;
            let path = names.get(prefab);
            animal(&path).then_some(())?;
            Some(WorldPin {
                uid,
                prefab,
                path,
                pos: floats(r.mark_pos?),
                rot: floats(r.mark_rot?),
                at: None,
                sink: None,
                sink_group: Vec::new(),
                sunk: false,
                unsaved: true,
                snapshot: String::new(),
                children: Vec::new(),
                population: None,
                group_spawn: false,
            })
        })
        .collect();
    out.sort_by_key(|p| p.uid);
    out
}

/// Each Gen2 entity's `gen2_state` row rewritten at the start mark (its pose then); without one
/// placed by file order, its latest rewrite whose entry is at or before `origin`.
fn start_marks(clocks: &[Rec], origin: f64) -> HashMap<u64, &Rec> {
    let starts = crate::clock_ticks::start_rewrites(clocks, origin);
    let mut mark: HashMap<u64, &Rec> = HashMap::new();
    for r in clocks.iter().filter(|r| r.clock == "gen2_state" && r.t <= origin && r.mark_pos.is_some()) {
        if let Some(e) = r.ent {
            let start = starts.contains(&std::ptr::from_ref(r));
            mark.entry(e).and_modify(|m| if start || (r.t > m.t && !starts.contains(&std::ptr::from_ref(*m))) { *m = r }).or_insert(r);
        }
    }
    mark
}

/// A Gen2 animal's prefab path; Gen2 scientists write the rows too, and ours' monuments spawn them.
fn animal(path: &str) -> bool {
    path.starts_with(AGENTS) && !path.contains("npcplayer")
}

/// A boot world pin of an unsaved animal a client saw (posed by its first snapshot, often minutes
/// into the window) takes its start-mark pose instead: where vanilla's stood as the window opened.
/// Returns how many moved.
pub fn seen_at_mark(world: &mut [Value], saved: &HashSet<u64>, clocks: &[Rec], origin: f64) -> usize {
    let mark = start_marks(clocks, origin);
    let mut moved = 0;
    for p in world.iter_mut().filter(|p| p.get("at").is_none()) {
        let Some(uid) = p["uid"].as_u64().filter(|u| !saved.contains(u)) else { continue };
        if !p["path"].as_str().is_some_and(animal) {
            continue;
        }
        let Some((pos, rot)) = mark.get(&uid).and_then(|r| Some((r.mark_pos?, r.mark_rot?))) else { continue };
        p["pos"] = serde_json::json!(floats(pos));
        p["rot"] = serde_json::json!(floats(rot));
        moved += 1;
    }
    moved
}

/// Adds [`pins`] to the pins' `world`, kept in uid order.
pub fn merge(world: &mut Vec<Value>, spawns: &[Spawn], clocks: &[Rec], origin: f64, uid_base: u64, names: &Names) {
    let new = pins(world, spawns, clocks, origin, uid_base, names);
    if new.is_empty() {
        return;
    }
    tracing::info!("tap spawns: {} unseen Gen2 animal spawns pinned", new.len());
    world.extend(new.iter().filter_map(|p| serde_json::to_value(p).ok()));
    world.sort_by_key(|p| p["uid"].as_u64().unwrap_or(0));
}

/// `npcs` (parents first) spawned after `origin`, their `spawn` record says: `at` on each and its children, on the
/// pins' clock. One without a record stands from the start; one under another entity (a shop's keeper) is its host's.
pub fn time_npcs(npcs: &mut [Value], spawns: &[Spawn], origin: f64) {
    let spawned: HashMap<u64, f64> = spawns.iter().filter(|s| !s.load && s.t > origin).map(|s| (s.uid, s.t - origin)).collect();
    let mut late: HashMap<u64, f64> = HashMap::new();
    for n in npcs {
        let (uid, parent) = (n["uid"].as_u64().unwrap_or(0), n["parent"].as_u64().unwrap_or(0));
        let own = spawned.get(&uid).filter(|_| parent == 0 && n["start"].is_null());
        if let Some(&t) = own.or_else(|| late.get(&parent)) {
            n["at"] = serde_json::json!(t);
            late.insert(uid, t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_npc_spawned_in_the_window_takes_its_children_along() {
        let npc = |uid: u64, parent: u64| serde_json::json!({"uid": uid, "parent": parent, "start": null});
        let mut npcs = [npc(10, 0), npc(20, 0), npc(30, 0), npc(11, 10), npc(21, 20), npc(41, 40), npc(12, 11)];
        npcs[2]["start"] = serde_json::json!({"t": -1.0});
        let spawns = [(145.0, 10), (145.5, 11), (90.0, 20), (150.0, 21), (101.0, 30), (110.0, 40), (110.0, 41)].map(|(t, uid)| spawn(t, uid, 7));
        time_npcs(&mut npcs, &spawns, 100.0);
        let at: Vec<Option<f64>> = npcs.iter().map(|n| n["at"].as_f64()).collect();
        assert_eq!(at, [Some(45.0), None, None, Some(45.0), None, None, Some(45.0)], "20 stood before, 30 was seen at the start, 41 is a shop's");
    }

    fn spawn(t: f64, uid: u64, prefab: u32) -> Spawn {
        Spawn { t, uid, prefab, load: false, pop: None }
    }

    fn entry(t: f64, ent: u64) -> Rec {
        let pos = Some([1.0f32, 2.0, 3.0].map(f32::to_bits));
        let rot = Some([0.0f32, 90.0, 0.0].map(f32::to_bits));
        Rec { t, clock: "gen2_state".into(), ent: Some(ent), state: Some("WaitForNavmesh".into()), pos, rot, ..Default::default() }
    }

    #[test]
    fn pins_unseen_animal_spawns_posed_by_their_first_entry() {
        let names = Names::from_pairs([(7, "assets/rust.ai/agents/bear/bear.prefab".into()), (8, "assets/bundled/prefabs/radtown/crate_tools.prefab".into())]);
        let world = vec![serde_json::json!({"uid": 503})];
        let spawns = [spawn(110.0, 501, 7), spawn(90.0, 502, 7), spawn(111.0, 503, 7), spawn(112.0, 504, 8), spawn(113.0, 505, 7), spawn(114.0, 400, 7)];
        let clocks = [entry(110.0, 501), entry(115.0, 501), entry(90.0, 502), entry(111.0, 503), entry(114.5, 505), entry(114.0, 400)];
        let p = pins(&world, &spawns, &clocks, 100.0, 450, &names);
        assert_eq!(p.len(), 1, "before origin, seen, not an animal, no entry at spawn, before uid_base: skipped");
        assert_eq!((p[0].uid, p[0].pos, p[0].rot, p[0].at), (501, [1.0, 2.0, 3.0], [0.0, 90.0, 0.0], Some(10.0)));
    }

    #[test]
    fn pins_pre_window_animals_at_their_latest_start_mark_pose() {
        let names = Names::from_pairs([(7, "assets/rust.ai/agents/bear/bear.prefab".into()), (9, "assets/rust.ai/agents/npcplayer/humannpc/scientist.prefab".into())]);
        let mark = |t: f64, ent: u64, prefab: u32, x: f32| Rec { mark_pos: Some([x, 0.0, 0.0].map(f32::to_bits)), mark_rot: Some([0.0f32; 3].map(f32::to_bits)), prefab: Some(prefab), ..entry(t, ent) };
        let world = vec![serde_json::json!({"uid": 602})];
        let saved = HashSet::from([603]);
        let clocks = [mark(90.0, 601, 7, 1.0), mark(99.0, 601, 7, 2.0), mark(101.0, 601, 7, 3.0), mark(99.0, 602, 7, 0.0), mark(99.0, 603, 7, 0.0), mark(99.0, 604, 9, 0.0), entry(99.0, 605)];
        let p = pre_window(&world, &saved, &clocks, 100.0, &names);
        assert_eq!(p.len(), 1, "pinned, saved, a scientist, no mark row: skipped");
        assert_eq!((p[0].uid, p[0].pos[0], p[0].at, p[0].unsaved), (601, 2.0, None, true), "the latest mark row at or before the origin");
    }

    #[test]
    fn boots_seen_unsaved_animals_at_their_start_mark_pose() {
        let bear = "assets/rust.ai/agents/bear/bear.prefab";
        let mark = |ent: u64| Rec { mark_pos: Some([5.0f32, 6.0, 7.0].map(f32::to_bits)), mark_rot: Some([0.0f32, 45.0, 0.0].map(f32::to_bits)), prefab: Some(7), ..entry(99.0, ent) };
        let pin = |uid: u64, path: &str| serde_json::json!({"uid": uid, "path": path, "pos": [1.0, 1.0, 1.0], "rot": [0.0, 0.0, 0.0]});
        let mut world = vec![pin(701, bear), pin(702, bear), pin(703, "assets/rust.ai/agents/npcplayer/x.prefab"), pin(704, bear), serde_json::json!({"uid": 705, "path": bear, "pos": [1.0, 1.0, 1.0], "at": 3.0})];
        let clocks = [mark(701), mark(702), mark(703), mark(705)];
        let n = seen_at_mark(&mut world, &HashSet::from([702]), &clocks, 100.0);
        assert_eq!(n, 1, "saved, a scientist, no mark row, an in-window spawn: kept");
        assert_eq!((world[0]["pos"][0].as_f64(), world[0]["rot"][1].as_f64(), world[1]["pos"][0].as_f64()), (Some(5.0), Some(45.0), Some(1.0)));
    }
}
