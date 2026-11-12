//! The sight oracle (docs/server/AI.md § Oracles): every sense tick in data/ai-lives/vision.jsonl
//! (`ai-vision`) re-runs from its entry snapshot and must leave vanilla's memory, target and refresh
//! time bit for bit. `RSF_AI_LIVES=<dir>` checks another trim; skipped when the file is missing.

use std::path::Path;

use rsf_ai::life::record::subtree_end;
use rsf_ai::life::{by_entity, facts, vision};

#[test]
fn sense_ticks() {
    let dir = std::env::var("RSF_AI_LIVES").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai-lives").into());
    let Ok(text) = std::fs::read_to_string(Path::new(&dir).join("vision.jsonl")) else {
        return println!("skipped: no {dir}/vision.jsonl");
    };
    let (mut ok, mut skipped, mut fails) = (0, 0, Vec::new());
    for (ent, s) in by_entity(&text) {
        let Some(team) = s.iter().find(|r| r.method() == "Tick" && r.f.contains("FSMComponent")).map(|t| facts::at_tick(t, false)) else { continue };
        for i in (0..s.len()).filter(|&i| vision::ran(&s[i])) {
            match vision::check(&team, &s, i, subtree_end(&s, i)) {
                Ok(true) => ok += 1,
                Ok(false) => skipped += 1,
                Err(e) => fails.push(format!("ent {ent}: {e}")),
            }
        }
    }
    let (known, fails): (Vec<String>, Vec<String>) = fails.into_iter().partition(|f| f.contains(vision::KNOWN_ORDER) || f.contains(vision::KNOWN_ULP));
    println!("sense ticks: {ok} exact, {skipped} with players (not checked), {} known gaps, {} differ", known.len(), fails.len());
    for f in fails.iter().chain(&known).take(5) {
        println!("{f}");
    }
    assert!(ok > 0, "no sense ticks in {dir}/vision.jsonl");
    assert!(fails.is_empty());
    assert!(known.len() * 100 <= ok, "known gaps above 1 %: {}", known.len());
}
