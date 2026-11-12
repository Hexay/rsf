//! The FSM oracle over vanilla's recorded animal lives (docs/server/AI.md § Oracle): every life in
//! data/ai-lives/*.jsonl (trimmed probe.jsonl, `ai-lives` bin) must replay without a difference.
//! `RSF_AI_LIVES=<probe.jsonl>` checks a fresh capture instead. `-- --nocapture` prints the table.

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

#[test]
fn lives() {
    let (mut pass, mut fail) = (0, 0);
    for path in inputs() {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for (ent, recs) in life::by_entity(&text) {
            let Some(l) = life::replay_basic(ent, recs) else { continue };
            match &l.err {
                None => pass += 1,
                Some(e) => {
                    fail += 1;
                    println!("FAIL {} ent {ent}: {} ticks, {} states: {e}", path.display(), l.ticks, l.states);
                }
            }
            if l.err.is_none() {
                println!("ok   {} ent {ent}: {} ticks, {} state changes", path.display(), l.ticks, l.states);
            }
        }
    }
    println!("lives: {pass} pass, {fail} fail");
    assert_eq!(fail, 0);
}
