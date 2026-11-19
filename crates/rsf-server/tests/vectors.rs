//! rsf-server ports against vanilla vectors (research/port-harness-design.md, docs/net/PROBES.md §
//! Vectors): `data/vectors/server/**/<Type.Method>.jsonl`, plus the pilot fns' older flat files.
//! `RSF_VECTORS=<substring>` filters by fn; `RSF_VECTORS_SHUFFLE=<seed>` runs twice in two
//! shuffled orders and fails when any outcome differs (state leaking between vectors).
#![allow(clippy::unwrap_used)]

use rsf_server::vector::ServerPort;
use rsf_vectors::Vector;
use rsf_vectors::check::{load_dir, run_all};

/// Flat `data/vectors/<fn>.jsonl` files checked here until their `server/` capture lands.
const PILOT: &[&str] = &["CCTV_RC.SetLookingAtPoint", "MiningQuarry.EngineSwitch", "BaseCombatEntity.DoRepair"];

fn vectors(root: &std::path::Path) -> Vec<Vector> {
    let server = root.join("data/vectors/server");
    let mut all = if server.exists() { load_dir(&server).unwrap() } else { Vec::new() };
    for f in PILOT {
        let p = root.join(format!("data/vectors/{f}.jsonl"));
        if p.exists() && !all.iter().any(|v| v.f == *f) {
            all.extend(rsf_vectors::format::load(&p).unwrap());
        }
    }
    let filter = std::env::var("RSF_VECTORS").unwrap_or_default();
    all.retain(|v| v.f.contains(&filter));
    all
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

#[test]
fn server_vectors() {
    let root = ServerPort::root();
    let mut all = vectors(&root);
    let started = std::time::Instant::now();
    let port = ServerPort::new(&root);
    let boot = started.elapsed();
    let seed = std::env::var("RSF_VECTORS_SHUFFLE").ok().and_then(|s| s.parse::<u64>().ok());
    if let Some(s) = seed {
        shuffle(&mut all, s.max(1));
    }
    let rep = run_all(&all, &port);
    print!("{}", rep.render());
    println!("== bench boot {:.1} s, vectors {:.1} s", boot.as_secs_f64(), (started.elapsed() - boot).as_secs_f64());
    if let Some(s) = seed {
        shuffle(&mut all, s.wrapping_mul(0x9e37_79b9_7f4a_7c15).max(1));
        let again = run_all(&all, &port);
        let moved: Vec<&String> = rep.outcomes.iter().filter(|(k, o)| again.outcomes.get(*k) != Some(*o)).map(|(k, _)| k).collect();
        assert!(moved.is_empty(), "outcomes differ between shuffled runs (leak): {moved:?}");
    }
    assert_eq!(rep.totals().1, 0, "vector failures");
}
