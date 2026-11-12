//! The FSM oracle over vanilla's recorded animal lives (docs/server/AI.md § Oracle): every life in
//! data/ai-lives/*.jsonl (trimmed probe.jsonl, `ai-lives` bin) must replay without a difference.
//! `RSF_AI_LIVES=<probe.jsonl>` checks a fresh capture instead. `-- --nocapture` prints the table
//! and what the port still takes from the records (`recorded answers`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rsf_ai::life;

fn inputs() -> Vec<PathBuf> {
    if let Some(p) = std::env::var_os("RSF_AI_LIVES") {
        return vec![p.into()];
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/ai-lives");
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|d| d.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// Ratchet: the recorded answers may only go down.
const MAX_ANSWERS: usize = 3035;

#[test]
fn lives() {
    let (mut pass, mut fail) = (0, 0);
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    let mut checked: BTreeMap<String, usize> = BTreeMap::new();
    for path in inputs() {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for (ent, recs) in life::by_entity(&text) {
            let Some(l) = life::replay_basic(ent, recs) else { continue };
            for (k, n) in &l.tally {
                *tally.entry(k.clone()).or_default() += n;
            }
            for (k, n) in &l.checked {
                *checked.entry(k.clone()).or_default() += n;
            }
            match &l.err {
                None => {
                    pass += 1;
                    println!("ok   {} ent {ent}: {} ticks, {} state changes", path.display(), l.ticks, l.states);
                }
                Some(e) => {
                    fail += 1;
                    println!("FAIL {} ent {ent}: {} ticks, {} states: {e}", path.display(), l.ticks, l.states);
                }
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
    assert_eq!(fail, 0);
    assert!(total <= MAX_ANSWERS, "recorded answers {total} > {MAX_ANSWERS}");
}
