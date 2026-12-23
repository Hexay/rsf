//! rsf-server ports against vanilla vectors (research/port-harness-design.md, docs/net/PROBES.md §
//! Vectors): `data/vectors/server/**/<Type.Method>.jsonl`.
//! `RSF_VECTORS=<substring>` filters by fn; `RSF_VECTORS_SHUFFLE=<seed>` runs twice in two
//! shuffled orders and fails when any outcome differs (state leaking between vectors).
//! `RSF_VECTORS_ALL=1` prints every vector's outcome and each shared tag's picked port (`SHARED`). `RSF_VECTORS_RANDLOG=<dir>` writes ours'
//! draw log per vector (`<dir>/<run>_<seq>.jsonl`, rand/log.rs shape). `RSF_VECTORS_STATUS=<file>` writes the
//! per-fn counts there (fixgate → `porttags select --vectors`). `RSF_VECTORS_DIR=<abs dir>` reads that dir
//! instead of `data/vectors/server`. `RSF_VECTORS_OUTCOMES=<file>` writes every vector's outcome and paired count
//! (`Report::outcomes_jsonl`); `RSF_VECTORS_EMIT=1` (feature `emit`) runs the emitted bodies (`with_emitted`):
//! both for the oracle batch (docs/oracle/BATCH.md). Fails listed in
//! `data/vectors/server/<dir>/known.txt` (or the shared `server/known.txt`) are reported, not failed. No bench (truth, map or colliders
//! missing) fails the test unless `RSF_VECTORS_ALLOW_NO_TRUTH=1`.
//! `RSF_VECTORS_BASELINE=<abs status.json>` (a master wave's `RSF_VECTORS_STATUS`, out/vectors-baseline/<sha>.json; fixgate
//! passes the merge base's) fails each fn that passes fewer vectors than there while it still has them: a pass turned
//! fail-unmodelled or skip is a regression, though neither alone fails the test (livestock-familiar, 2026-11-26).
//! A vector listed in known.txt excuses its lost pass, whatever its outcome now.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::io::Write as _;

use rsf_server::vector::ServerPort;
use rsf_vectors::check::{Outcome, load_dir, run_all};
use rsf_vectors::Vector;

/// `data/vectors/server`, or `RSF_VECTORS_DIR` (absolute: a private capture's vectors, PROBES.md § Passive capture).
fn server_dir(root: &std::path::Path) -> std::path::PathBuf {
    std::env::var_os("RSF_VECTORS_DIR").map_or_else(|| root.join("data/vectors/server"), std::path::PathBuf::from)
}

fn vectors(root: &std::path::Path) -> Vec<Vector> {
    let server = server_dir(root);
    let mut all = if server.exists() { load_dir(&server).unwrap() } else { Vec::new() };
    let filter = std::env::var("RSF_VECTORS").unwrap_or_default();
    all.retain(|v| v.f.contains(&filter));
    all
}

/// `<fn> <src> # why` lines → (key, why).
fn known_lines(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            // srcs hold `#` (`server-turrets#1`): the reason starts at " # "
            let (key, why) = l.split_once(" # ").unwrap_or((l, ""));
            let key = key.split_whitespace().collect::<Vec<_>>().join(" ");
            (!key.is_empty()).then(|| (key, why.trim().to_owned()))
        })
        .collect()
}

/// `server/known.txt` plus each `server/<dir>/known.txt`, whose lines must name a vector of that dir.
/// Per-dir files keep vector branches from colliding on one append-only file.
fn known(root: &std::path::Path) -> BTreeMap<String, String> {
    let server = server_dir(root);
    let mut out: BTreeMap<String, String> =
        known_lines(&std::fs::read_to_string(server.join("known.txt")).unwrap_or_default()).into_iter().collect();
    let Ok(dirs) = std::fs::read_dir(&server) else { return out };
    let mut misplaced = Vec::new();
    for d in dirs.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()) {
        let Ok(text) = std::fs::read_to_string(d.join("known.txt")) else { continue };
        let srcs: std::collections::HashSet<String> = load_dir(&d).unwrap().into_iter().map(|v| format!("{} {}", v.f, v.src)).collect();
        for (k, why) in known_lines(&text) {
            if !srcs.contains(&k) {
                misplaced.push(format!("{}: {k}", d.display()));
            }
            out.insert(k, why);
        }
    }
    assert!(misplaced.is_empty(), "known.txt lines naming no vector of their dir (move or drop them): {misplaced:#?}");
    out
}

/// `<fn>: pass <a> → <b> …` per fn of `now` (status_json shape) that lost more passes than vectors since `base`,
/// less its vectors `known.txt` lists (`excused`: fn → count not passing).
fn regressions(base: &serde_json::Value, now: &serde_json::Value, excused: &BTreeMap<String, u64>) -> Vec<String> {
    let n = |o: &serde_json::Value, k: &str| o.get(k).and_then(serde_json::Value::as_u64).unwrap_or(0);
    let total = |o: &serde_json::Value| ["pass", "fail", "skip", "fail_unmodelled"].iter().map(|k| n(o, k)).sum::<u64>();
    let Some(now) = now.as_object() else { return Vec::new() };
    now.iter()
        .filter_map(|(f, c)| {
            let b = base.get(f)?;
            let lost = n(b, "pass").saturating_sub(n(c, "pass"));
            let removed = total(b).saturating_sub(total(c)) + excused.get(f).copied().unwrap_or(0);
            (lost > removed).then(|| {
                format!("{f}: pass {} → {} (now {} fail-unmodelled, {} skip, {} fail)", n(b, "pass"), n(c, "pass"), n(c, "fail_unmodelled"), n(c, "skip"), n(c, "fail"))
            })
        })
        .collect()
}

#[test]
fn regressions_count_passes_lost_while_vectors_remain() {
    let base = serde_json::json!({ "A.a": { "pass": 6, "fail": 0, "skip": 0 }, "B.b": { "pass": 3, "fail": 0, "skip": 0 }, "C.c": { "pass": 2, "fail": 0, "skip": 0 } });
    let now = serde_json::json!({
        "A.a": { "pass": 0, "fail": 0, "skip": 0, "fail_unmodelled": 6 },
        "B.b": { "pass": 1, "fail": 0, "skip": 0 },
        "C.c": { "pass": 1, "fail": 0, "skip": 1 },
        "D.d": { "pass": 0, "fail": 0, "skip": 4 },
    });
    let r = regressions(&base, &now, &BTreeMap::new());
    assert_eq!(r.len(), 2, "{r:?}");
    assert!(r[0].starts_with("A.a: pass 6 → 0 (now 6 fail-unmodelled"), "{r:?}");
    assert!(r[1].starts_with("C.c: pass 2 → 1"), "{r:?}");
    let listed = BTreeMap::from([("C.c".to_owned(), 1)]);
    assert_eq!(regressions(&base, &now, &listed).len(), 1, "a known.txt vector excuses its lost pass");
}

/// xorshift Fisher–Yates: reproducible without a rand dependency.
fn shuffle(v: &mut [Vector], mut s: u64) {
    for i in (1..v.len()).rev() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        v.swap(i, (s % (i as u64 + 1)) as usize);
    }
}

/// `<a> → <b>`, each from 80 chars before they part.
fn parting(a: &str, b: &str) -> String {
    let same = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let part = |s: &str| s.chars().skip(same.saturating_sub(80)).take(160).collect::<String>();
    format!("{} → {}", part(a), part(b))
}

#[test]
fn every_also_row_has_a_callable_port() {
    let stale = rsf_server::vector::stale_also();
    assert!(stale.is_empty(), "vector/also.rs: no invoker for the port, a port of its own, or out of order: {stale:?}");
}

#[test]
fn server_vectors() {
    let root = ServerPort::root();
    let started = std::time::Instant::now();
    let port = ServerPort::new(&root);
    #[cfg(feature = "emit")]
    let port = if std::env::var_os("RSF_VECTORS_EMIT").is_some() { port.with_emitted() } else { port };
    #[cfg(not(feature = "emit"))]
    assert!(std::env::var_os("RSF_VECTORS_EMIT").is_none(), "RSF_VECTORS_EMIT needs --features emit");
    let boot = started.elapsed();
    if rsf_vectors::board::leg(port.bench_error().map_or(Ok(&port), Err)) {
        return;
    }
    let mut all = vectors(&root);
    if let Some(why) = port.bench_error() {
        let allowed = std::env::var_os("RSF_VECTORS_ALLOW_NO_TRUTH").is_some();
        assert!(all.is_empty() || allowed, "{} vectors but no bench ({why}); RSF_VECTORS_ALLOW_NO_TRUTH=1 skips them", all.len());
        println!("== NO BENCH, every vector skips: {why}");
    }
    let seed = std::env::var("RSF_VECTORS_SHUFFLE").ok().and_then(|s| s.parse::<u64>().ok());
    if let Some(s) = seed {
        shuffle(&mut all, s.max(1));
    }
    let rep = run_all(&all, &port);
    print!("{}", rep.render());
    if std::env::var_os("RSF_VECTORS_ALL").is_some() {
        rep.outcomes.iter().for_each(|(k, o)| println!("  {k}: {o:?}"));
        for (tag, picked, sites) in rsf_server::vector::shared_tags() {
            println!("SHARED {tag}: {picked} of {sites:?}");
        }
    }
    println!("== bench boot {:.1} s, vectors {:.1} s", boot.as_secs_f64(), (started.elapsed() - boot).as_secs_f64());
    if let Ok(path) = std::env::var("RSF_VECTORS_STATUS") {
        std::fs::write(&path, rep.status_json().to_string()).unwrap();
    }
    rep.outcomes_to_env();
    if let Some(s) = seed {
        shuffle(&mut all, s.wrapping_mul(0x9e37_79b9_7f4a_7c15).max(1));
        let again = run_all(&all, &port);
        let differ = rep.outcomes.iter().filter(|(k, o)| again.outcomes.get(*k) != Some(*o));
        let moved: Vec<String> = differ.map(|(k, o)| format!("{k}: {}", parting(&format!("{o:?}"), &format!("{:?}", again.outcomes.get(k))))).collect();
        assert!(moved.is_empty(), "outcomes differ between shuffled runs (leak): {moved:?}");
    }
    let collisions = rsf_server::vector::field_collisions();
    if let Ok(path) = std::env::var("RSF_FIELD_COLLISIONS") {
        std::fs::write(&path, collisions.iter().map(|c| format!("{c}\n")).collect::<String>()).unwrap();
    }
    let known = known(&root);
    let (mut unknown, mut pass, mut skip, mut kn, mut fu) = (Vec::new(), 0, 0, 0, 0);
    for (k, o) in &rep.outcomes {
        match (o, known.get(k)) {
            (Outcome::Fail(_), Some(why)) => {
                kn += 1;
                println!("KNOWN {k}: {why}");
            }
            (Outcome::Fail(_), None) => unknown.push(k),
            (Outcome::Pass, known) => {
                pass += 1;
                if known.is_some() {
                    println!("known.txt: {k} no longer fails: drop it");
                }
            }
            (Outcome::Skip(_), _) => skip += 1,
            // not a test failure: rsf_vectors::Outcome::FailUnmodelled
            (Outcome::FailUnmodelled(_), _) => fu += 1,
        }
    }
    // std::io::stderr() bypasses libtest's capture: the summary shows without --nocapture
    _ = writeln!(std::io::stderr(), "vectors: {pass} pass, {kn} known, {skip} skip, {fu} fail-unmodelled, {} fail", unknown.len());
    assert!(unknown.is_empty(), "vector failures: {unknown:?}");
    assert!(collisions.is_empty(), "2+ watch::Field registrations read one entity (src/vector/fields.rs `field`): {collisions:?}");
    // a filtered run or a missing bench can't be judged against a full baseline
    if let Ok(path) = std::env::var("RSF_VECTORS_BASELINE")
        && port.bench_error().is_none()
        && std::env::var_os("RSF_VECTORS").is_none()
    {
        let base: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut excused: BTreeMap<String, u64> = BTreeMap::new();
        for (k, o) in &rep.outcomes {
            if !matches!(o, Outcome::Pass) && known.contains_key(k) {
                *excused.entry(k.split_once(' ').map_or(k.as_str(), |(f, _)| f).to_owned()).or_default() += 1;
            }
        }
        let lost = regressions(&base, &rep.status_json(), &excused);
        _ = writeln!(std::io::stderr(), "vectors: {} fn(s) passing fewer vectors than baseline {path}", lost.len());
        assert!(lost.is_empty(), "vector regressions against {path}:\n{}", lost.join("\n"));
    }
}
