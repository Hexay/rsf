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
            unsaved: false,
            snapshot: String::new(),
            children: Vec::new(),
            population: s.pop,
        });
    }
    out
}

/// The in-window population spawns' uids (uid past `uid_base`, at or after `origin`) by
/// `Spawnable.Population`, in uid order: rsf-server's `population_ids` (entity::id_pins).
pub fn population_ids(spawns: &[Spawn], origin: f64, uid_base: u64) -> std::collections::BTreeMap<u32, Vec<u64>> {
    let mut out: std::collections::BTreeMap<u32, Vec<u64>> = Default::default();
    for s in spawns.iter().filter(|s| !s.load && s.uid > uid_base && s.t >= origin) {
        if let Some(pop) = s.pop {
            out.entry(pop).or_default().push(s.uid);
        }
    }
    out.values_mut().for_each(|v| v.sort_unstable());
    out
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
