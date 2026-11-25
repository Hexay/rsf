//! `rsre emit` as a hand-port bug finder (research/emit/CORE.md): every vector of the server suites
//! whose fn has an emitted body runs once through the hand port and once through the emitted body.
//! Prints `HAND-BUG?` for each fn where the emitted body passes a vector the hand port fails (a
//! hand-port bug candidate), `EMIT-FAIL` where only the hand port passes (a binding or emitter bug),
//! and the skip causes ranked. `RSF_EMIT_DIRS` (space-separated suite dirs) narrows the run; it must
//! match `tools/emit-vectors.sh`'s list.
//! `cargo test --profile sim -p rsf-server --features emit --test emit_vectors -- --nocapture`.
#![cfg(feature = "emit")]
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashSet};

use rsf_server::vector::ServerPort;
use rsf_vectors::check::{Outcome, load_dir, run_all};

#[derive(Default)]
struct Row {
    both: usize,
    hand_only: usize,
    emit_only: usize,
    neither: usize,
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

fn fail_why(o: &Outcome) -> Option<&str> {
    match o {
        Outcome::Fail(w) | Outcome::FailUnmodelled(w) => Some(w),
        _ => None,
    }
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

#[test]
fn emit_vs_hand() {
    let root = ServerPort::root();
    let base = root.join("data/vectors/server");
    let dirs: Vec<String> = match std::env::var("RSF_EMIT_DIRS") {
        Ok(d) => d.split_whitespace().map(str::to_owned).collect(),
        Err(_) => {
            let mut d: Vec<String> = std::fs::read_dir(&base).unwrap().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            d.sort();
            d
        }
    };
    let mut vectors = Vec::new();
    for d in &dirs {
        vectors.extend(load_dir(&base.join(d)).unwrap());
    }
    // every vector runs (each run's probed set is all of its fns); only emitted fns are reported
    let emitted: HashSet<String> = vectors.iter().map(|v| v.f.clone()).filter(|f| rsf_server::emit::harness::get(f).is_some()).collect();
    // one bench at a time (each loads the map)
    let hand = {
        let port = ServerPort::new(&root);
        if let Some(why) = port.bench_error() {
            println!("no bench: {why}");
            return;
        }
        run_all(&vectors, &port)
    };
    let emit = run_all(&vectors, &ServerPort::new(&root).with_emitted());
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let mut skips: BTreeMap<String, usize> = BTreeMap::new();
    for (key, h) in &hand.outcomes {
        let e = &emit.outcomes[key];
        let f = key.split(' ').next().unwrap().to_string();
        if !emitted.contains(&f) {
            continue;
        }
        let r = rows.entry(f).or_default();
        if let Outcome::Skip(why) = e {
            *skips.entry(cut(why, 90)).or_default() += 1;
        }
        match (kind(h), kind(e)) {
            (Some(true), Some(true)) => r.both += 1,
            (Some(true), _) => {
                r.hand_only += 1;
                if let Some(why) = fail_why(e) {
                    r.first_emit_fail.get_or_insert(format!("{key}: {why}"));
                }
            }
            (_, Some(true)) => {
                r.emit_only += 1;
                if let Some(why) = fail_why(h) {
                    r.first_hand_fail.get_or_insert(format!("{key}: {why}"));
                }
            }
            _ => r.neither += 1,
        }
    }
    let (mut b, mut ho, mut eo, mut n) = (0, 0, 0, 0);
    for (f, r) in &rows {
        println!("{f}: both {} hand-only {} emit-only {} neither {}", r.both, r.hand_only, r.emit_only, r.neither);
        (b, ho, eo, n) = (b + r.both, ho + r.hand_only, eo + r.emit_only, n + r.neither);
    }
    for (f, r) in &rows {
        if let Some(e) = &r.first_hand_fail {
            println!("HAND-BUG? {f} ({} vectors): {}", r.emit_only, cut(e, 400));
        }
    }
    for (f, r) in &rows {
        if let Some(e) = &r.first_emit_fail {
            println!("EMIT-FAIL {f}: {}", cut(e, 300));
        }
    }
    let mut ranked: Vec<_> = skips.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (why, c) in ranked.iter().take(40) {
        println!("SKIP {c} {why}");
    }
    let count = |o: &rsf_vectors::run::Report| {
        o.outcomes.iter().filter(|(k, _)| emitted.contains(k.split(' ').next().unwrap())).fold([0; 3], |mut c, (_, x)| {
            c[match kind(x) {
                Some(true) => 0,
                Some(false) => 1,
                None => 2,
            }] += 1;
            c
        })
    };
    println!("== suites {}; hand pass/fail/skip {:?}; emitted {:?}", dirs.len(), count(&hand), count(&emit));
    println!("== emit A/B: fns {}; vectors both {b} hand-only {ho} emit-only {eo} neither {n}", rows.len());
}
