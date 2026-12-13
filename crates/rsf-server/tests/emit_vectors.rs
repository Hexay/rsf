//! `rsre emit` as a hand-port bug finder (research/emit/CORE.md): every vector of the server suites
//! whose fn has an emitted body runs once through the hand port and once through the emitted body.
//! Prints `HAND-BUG?` for each fn where the emitted body passes a vector the hand port fails (a
//! hand-port bug candidate), `ARTEFACT` where that is a known harness gap ([`ARTEFACTS`]), `COVERS`
//! where it passes what the hand port skips (coverage, not a disagreement),
//! `EMIT-FAIL` where only the hand port passes (a binding or emitter bug), and the skip causes
//! ranked. A pass whose emitted run bound a field through the harness's own member paths counts
//! apart (`via registry`): it isn't independent of the harness. `RSF_EMIT_DIRS` (space-separated
//! suite dirs) narrows the run; `RSF_EMIT_SKIPS=<n>` ranks n skip causes; `RSF_EMIT_HAND_FAILS=1`
//! prints every vector the hand port fails (`HAND-FAIL`), `RSF_EMIT_FAILS=1` every one the emitted body
//! fails (`EMITTED-FAIL`). `RSF_EMIT_STATUS=<file>` writes the emitted
//! bodies' per-fn status there.
//! `cargo test --profile sim -p rsf-server --features emit --test emit_vectors -- --nocapture`.
#![cfg(feature = "emit")]
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashSet};

use rsf_server::vector::ServerPort;
use rsf_vectors::check::{Outcome, load_dir, run_all};

/// Emit-only vectors that are a harness gap on the hand side, not a hand-port bug: fn, why.
const ARTEFACTS: &[(&str, &str)] = &[
    (
        "ArrowWeapon.ForceSendMagazine",
        "the hand invoker takes no SaveInfo, so it reports no msg; vanilla's override is `return true` and leaves the msg as it came",
    ),
    (
        "DecayEntity.StopBeingDemolishable",
        "the tag's hand port is the per-frame timer system (building/block.rs placed_timers): its invoker runs the due timers, not this entity's call",
    ),
];

#[derive(Default)]
struct Row {
    both: usize,
    both_via: usize,
    hand_only: usize,
    emit_only: usize,
    emit_only_via: usize,
    /// The emitted body passes where the hand port skips: coverage, not a disagreement.
    emit_covers: usize,
    neither: usize,
    /// The emitted body's own pass/fail/skip, whatever the hand port did.
    emit: [usize; 3],
    first_emit_fail: Option<String>,
    first_hand_fail: Option<String>,
    first_hand_skip: Option<String>,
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

fn artefact(f: &str) -> Option<&'static str> {
    ARTEFACTS.iter().find(|(a, _)| *a == f).map(|(_, why)| *why)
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
    rsf_server::emit::harness::via_registry();
    let emit = run_all(&vectors, &ServerPort::new(&root).with_emitted());
    emit.status_to_env("RSF_EMIT_STATUS", None);
    let via = rsf_server::emit::harness::via_registry();
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let mut skips: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for (key, h) in &hand.outcomes {
        let e = &emit.outcomes[key];
        let f = key.split(' ').next().unwrap().to_string();
        if !emitted.contains(&f) {
            continue;
        }
        if let Outcome::Skip(why) = e {
            *skips.entry(cut(why, 90)).or_default().entry(f.clone()).or_default() += 1;
        }
        let r = rows.entry(f).or_default();
        let v = via.contains(key);
        r.emit[match kind(e) {
            Some(true) => 0,
            Some(false) => 1,
            None => 2,
        }] += 1;
        if kind(h) == Some(false) && std::env::var_os("RSF_EMIT_HAND_FAILS").is_some() {
            println!("HAND-FAIL {key}: {}", cut(fail_why(h).unwrap_or_default(), 300));
        }
        if kind(e) == Some(false) && std::env::var_os("RSF_EMIT_FAILS").is_some() {
            println!("EMITTED-FAIL {key}: {}", cut(fail_why(e).unwrap_or_default(), 300));
        }
        if kind(h) != Some(true) && kind(e) == Some(false) {
            r.first_emit_fail.get_or_insert_with(|| format!("{key}: {}", fail_why(e).unwrap_or_default()));
        }
        match (kind(h), kind(e)) {
            (Some(true), Some(true)) if v => r.both_via += 1,
            (Some(true), Some(true)) => r.both += 1,
            (Some(true), _) => {
                r.hand_only += 1;
                if let Some(why) = fail_why(e) {
                    r.first_emit_fail.get_or_insert(format!("{key}: {why}"));
                }
            }
            (None, Some(true)) => {
                r.emit_covers += 1;
                if let Outcome::Skip(why) = h {
                    r.first_hand_skip.get_or_insert(format!("{key}: {why}"));
                }
            }
            (_, Some(true)) => {
                if v {
                    r.emit_only_via += 1;
                } else {
                    r.emit_only += 1;
                }
                if let Some(why) = fail_why(h) {
                    r.first_hand_fail.get_or_insert(format!("{key}: {why}"));
                }
            }
            _ => r.neither += 1,
        }
    }
    let mut t = Row::default();
    let mut artefacts = 0;
    for (f, r) in &rows {
        println!(
            "{f}: both {} (+{} via registry) hand-only {} emit-only {} (+{} via registry) emit-covers {} neither {}; emit pass/fail/skip {:?}",
            r.both, r.both_via, r.hand_only, r.emit_only, r.emit_only_via, r.emit_covers, r.neither, r.emit
        );
        t.emit_covers += r.emit_covers;
        t.both += r.both;
        t.both_via += r.both_via;
        t.hand_only += r.hand_only;
        t.neither += r.neither;
        if artefact(f).is_some() {
            artefacts += r.emit_only + r.emit_only_via;
        } else {
            t.emit_only += r.emit_only;
            t.emit_only_via += r.emit_only_via;
        }
    }
    for (f, r) in &rows {
        let Some(e) = &r.first_hand_fail else { continue };
        let n = r.emit_only + r.emit_only_via;
        match artefact(f) {
            Some(why) => println!("ARTEFACT {f} ({n} vectors): {why}"),
            None => println!("HAND-BUG? {f} ({n} vectors, {} via registry): {}", r.emit_only_via, cut(e, 400)),
        }
    }
    for (f, r) in &rows {
        if let Some(s) = &r.first_hand_skip {
            println!("COVERS {f} ({} vectors): hand skips: {}", r.emit_covers, cut(s, 300));
        }
    }
    for (f, r) in &rows {
        if let Some(e) = &r.first_emit_fail {
            println!("EMIT-FAIL {f}: {}", cut(e, 300));
        }
    }
    let mut ranked: Vec<_> = skips.into_iter().map(|(why, fns)| (fns.values().sum::<usize>(), why, fns)).collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let shown = std::env::var("RSF_EMIT_SKIPS").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    for (c, why, fns) in ranked.iter().take(shown) {
        let mut top: Vec<_> = fns.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1));
        let top: Vec<String> = top.iter().take(4).map(|(f, n)| format!("{f} {n}")).collect();
        println!("SKIP {c} {why} [{}]", top.join(", "));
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
    println!(
        "== emit A/B: fns {}; vectors both {} (+{} via registry) hand-only {} emit-only {} (+{} via registry, {artefacts} artefact) emit-covers {} neither {}",
        rows.len(),
        t.both,
        t.both_via,
        t.hand_only,
        t.emit_only,
        t.emit_only_via,
        t.emit_covers,
        t.neither
    );
}
