//! The FSM oracle over vanilla's recorded animal lives (docs/server/AI.md § Oracle): every life in
//! data/ai-lives/basic.jsonl (trimmed probe.jsonl, `ai-lives` bin) must replay without a difference.
//! With vanilla's libRustNative and the det start navmesh at hand (`RSF_RUSTNATIVE`,
//! `RSF_NAVMESH`) the agents run on ours' locomotion, their state at every tick checked bit for bit
//! against `ticks.jsonl`; `RSF_AI_LIVES=<dir>` checks another trim.
//! `-- --nocapture` prints the table and what the port still takes from the records.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rsf_ai::life;
use rsf_ai::life::loco::World;

fn path(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var).map_or_else(|| default.into(), Into::into)
}

/// Ratchets: the recorded answers may only go down, on ours' locomotion / without it (the agent's
/// leaves answered too).
const MAX_ANSWERS: usize = 408;
const MAX_ANSWERS_NO_LOCO: usize = 3205;

#[test]
fn lives() {
    let dir = path("RSF_AI_LIVES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai-lives"));
    let read = |n: &str| std::fs::read_to_string(Path::new(&dir).join(n)).unwrap_or_default();
    let lib = path("RSF_RUSTNATIVE", "/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so");
    let nav = path("RSF_NAVMESH", concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/nav/ai3c-start-26139947.navmesh"));
    let world = if std::env::var_os("RSF_AI_NO_LOCO").is_some() { None } else { World::load(lib, nav, &read("nav.jsonl"), &read("clock.jsonl")) };
    println!("locomotion: {}", if world.is_some() { "ours" } else { "answered (no libRustNative/navmesh)" });
    let (mut pass, mut fail) = (0, 0);
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    let mut checked: BTreeMap<String, usize> = BTreeMap::new();
    let text = read("basic.jsonl");
    let lives = life::by_entity(&text);
    let mut world = world;
    if let Some(w) = &mut world {
        let ticks = path("RSF_AI_TICKS", &Path::new(&dir).join("ticks.jsonl").to_string_lossy());
        let ents: Vec<u64> = lives.keys().copied().collect();
        w.expect = life::loco::expectations(&ticks.to_string_lossy(), &ents);
        println!("agent ticks checked: {}", w.expect.len());
    }
    for (ent, recs) in lives {
        let Some(l) = life::replay_basic(ent, recs, world.as_ref()) else { continue };
        for (k, n) in &l.tally {
            *tally.entry(k.clone()).or_default() += n;
        }
        for (k, n) in &l.checked {
            *checked.entry(k.clone()).or_default() += n;
        }
        match &l.err {
            None => {
                pass += 1;
                println!("ok   ent {ent}: {} ticks, {} state changes", l.ticks, l.states);
            }
            Some(e) => {
                fail += 1;
                println!("FAIL ent {ent}: {} ticks, {} states: {e}", l.ticks, l.states);
            }
        }
    }
    println!("computed by ours and confirmed: {}", checked.values().sum::<usize>());
    for (k, n) in &checked {
        println!("  {n:6} {k}");
    }
    let total: usize = tally.values().sum();
    println!("recorded answers: {total}");
    for (k, n) in &tally {
        println!("  {n:6} {k}");
    }
    println!("lives: {pass} pass, {fail} fail");
    assert!(pass > 0, "no lives in {}", dir.display());
    assert_eq!(fail, 0);
    let max = if world.is_some() { MAX_ANSWERS } else { MAX_ANSWERS_NO_LOCO };
    assert!(total <= max, "recorded answers {total} > {max}");
}
