//! Emit pilot (research/emit/PILOT.md): every io vector whose fn `rsre emit` generated, run once
//! through the hand port and once through the emitted body; prints the A/B per fn.
//! `cargo test -p rsf-io --features emit --test emit_vectors -- --nocapture`. `RSF_EMIT_STATUS=<file>`
//! writes the emitted bodies' per-fn status there (all fns, emitted or not: porttags passing.rs keys by fn).
#![cfg(feature = "emit")]

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use rsf_io::vector::{IoPort, run_with};
use rsf_vectors::Vector;
use rsf_vectors::check::{Observed, Outcome, Port};
use serde_json::Value;

/// The emitted bodies under the hand port's comparison rules.
struct EmitPort;

impl Port for EmitPort {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        run_with(v, probed, rsf_io::emit::harness::get(&v.f), None)
    }
    fn ignored(&self, ty: &str, field: &str) -> bool {
        IoPort.ignored(ty, field)
    }
    fn unordered_calls(&self, f: &str) -> bool {
        IoPort.unordered_calls(f)
    }
    fn normalize_static(&self, key: &str, v: &Value) -> Value {
        IoPort.normalize_static(key, v)
    }
    fn normalize_field(&self, ty: &str, field: &str, v: &Value) -> Value {
        IoPort.normalize_field(ty, field, v)
    }
}

#[derive(Default)]
struct Row {
    both: usize,
    hand_only: usize,
    emit_only: usize,
    neither: usize,
    emit_skip: BTreeMap<String, usize>,
    first_emit_fail: Option<String>,
    first_hand_fail: Option<String>,
}

fn kind(o: &Outcome) -> Option<bool> {
    match o {
        Outcome::Pass => Some(true),
        Outcome::Fail(_) | Outcome::FailUnmodelled(_) => Some(false),
        Outcome::Skip(_) => None,
    }
}

#[test]
fn emit_vs_hand() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let s = p.payload().downcast_ref::<String>().map(String::as_str).or_else(|| p.payload().downcast_ref::<&str>().copied()).unwrap_or("");
        if !(s.starts_with(rsf_io::kind::UNPORTED) || s.starts_with(rsf_emit::UNBOUND) || s.starts_with("not yet implemented: emit")) {
            hook(p)
        }
    }));
    if rsf_vectors::board::leg(Ok(&EmitPort)) {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors");
    let mut dirs: Vec<_> = std::fs::read_dir(&root).unwrap().filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("io-"))).collect();
    dirs.push(root.clone());
    dirs.sort();
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let mut emit_status = serde_json::json!({});
    for dir in dirs {
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
        files.sort();
        // a whole capture run, so each vector's probe set is its run's (rsf_vectors::run::run_all)
        let mut vectors: Vec<Vector> = Vec::new();
        for p in &files {
            vectors.extend(rsf_vectors::format::load(p).unwrap_or_else(|e| panic!("{e}")));
        }
        let emitted: HashSet<String> = vectors.iter().map(|v| v.f.clone()).filter(|f| rsf_io::emit::harness::get(f).is_some()).collect();
        if emitted.is_empty() {
            continue;
        }
        let hand = rsf_vectors::run::run_all(&vectors, &IoPort);
        let emit = rsf_vectors::run::run_all(&vectors, &EmitPort);
        rsf_vectors::run::add_status(&mut emit_status, &emit.status_json());
        for (key, h) in &hand.outcomes {
            let e = &emit.outcomes[key];
            let f = key.split(' ').next().unwrap().to_string();
            if !emitted.contains(&f) {
                continue;
            }
            let r = rows.entry(f).or_default();
            if let Outcome::Skip(why) = e {
                *r.emit_skip.entry(why.chars().take(70).collect()).or_default() += 1;
            }
            match (kind(h), kind(e)) {
                (Some(true), Some(true)) => r.both += 1,
                (Some(true), _) => {
                    r.hand_only += 1;
                    if let Outcome::Fail(why) = e {
                        r.first_emit_fail.get_or_insert(format!("{key}: {why}"));
                    }
                }
                (_, Some(true)) => {
                    r.emit_only += 1;
                    if let Outcome::Fail(why) = h {
                        r.first_hand_fail.get_or_insert(format!("{key}: {why}"));
                    }
                }
                _ => r.neither += 1,
            }
        }
    }
    let (mut b, mut ho, mut eo, mut n) = (0, 0, 0, 0);
    for (f, r) in &rows {
        println!("{f}: both {} hand-only {} emit-only {} neither {} {:?}", r.both, r.hand_only, r.emit_only, r.neither, r.emit_skip);
        (b, ho, eo, n) = (b + r.both, ho + r.hand_only, eo + r.emit_only, n + r.neither);
    }
    for (f, r) in &rows {
        if let Some(e) = &r.first_emit_fail {
            println!("EMIT-FAIL {f}: {}", e.chars().take(300).collect::<String>());
        }
        if let Some(e) = &r.first_hand_fail {
            println!("HAND-FAIL {f}: {}", e.chars().take(300).collect::<String>());
        }
    }
    rsf_vectors::run::Report::default().status_to_env("RSF_EMIT_STATUS", Some(&emit_status));
    let fns_both = rows.values().filter(|r| r.both > 0 && r.hand_only == 0).count();
    println!("== emit A/B: fns {} (all-pass-both {fns_both}); vectors both {b} hand-only {ho} emit-only {eo} neither {n}", rows.len());
}
