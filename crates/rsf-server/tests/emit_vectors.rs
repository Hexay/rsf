//! `rsre emit` core binding (research/emit/CORE.md): every vector of the core sets whose fn has an
//! emitted body, run once through the hand port and once through the emitted body; prints the A/B per fn.
//! `cargo test -p rsf-server --features emit --test emit_vectors -- --nocapture`.
#![cfg(feature = "emit")]
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashSet};

use rsf_server::vector::ServerPort;
use rsf_vectors::check::{Outcome, load_dir, run_all};

const DIRS: &[&str] = &["core-entity", "core-entity2", "core-entity3", "core-bag", "core-player", "core-player2", "core-player3"];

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
        Outcome::Fail(_) => Some(false),
        Outcome::Skip(_) => None,
    }
}

#[test]
fn emit_vs_hand() {
    let root = ServerPort::root();
    let mut vectors = Vec::new();
    for d in DIRS {
        vectors.extend(load_dir(&root.join("data/vectors/server").join(d)).unwrap());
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
    for (key, h) in &hand.outcomes {
        let e = &emit.outcomes[key];
        let f = key.split(' ').next().unwrap().to_string();
        if !emitted.contains(&f) {
            continue;
        }
        let r = rows.entry(f).or_default();
        if let Outcome::Skip(why) = e {
            *r.emit_skip.entry(why.chars().take(90).collect()).or_default() += 1;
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
            _ => {
                r.neither += 1;
                if let Outcome::Fail(why) = e {
                    r.first_emit_fail.get_or_insert(format!("{key}: {why}"));
                }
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
    let outcome = |o: &rsf_vectors::run::Report| {
        o.outcomes.iter().filter(|(k, _)| emitted.contains(k.split(' ').next().unwrap())).fold([0; 3], |mut c, (_, x)| {
            c[match x {
                Outcome::Pass => 0,
                Outcome::Fail(_) => 1,
                Outcome::Skip(_) => 2,
            }] += 1;
            c
        })
    };
    let (hc, ec) = (outcome(&hand), outcome(&emit));
    println!("== hand pass/fail/skip {hc:?}; emitted {ec:?}");
    println!("== emit A/B: fns {}; vectors both {b} hand-only {ho} emit-only {eo} neither {n}", rows.len());
}
