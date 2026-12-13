//! Callee pairing in `extract` (crates/rsf-vectors/src/extract.rs `take_kids`).
#![allow(clippy::unwrap_used)]

use rsf_vectors::extract::{Options, extract};
use serde_json::{Value, json};

fn rec(seq: u64, f: &str, depth: u64, skip: bool) -> Value {
    if skip {
        return json!({"seq": seq, "fn": f, "depth": depth, "skip": true});
    }
    let snap = json!({"nodes": [{"id": 7, "type": "AutoTurret", "v": {}}]});
    json!({"seq": seq, "fn": f, "depth": depth, "ent": 7, "v": {}, "pre": snap, "post": snap})
}

/// cap-trial4's ByteQuadtree.UpdateValues: 436,905 callees under one call took hours when each rescanned its siblings.
#[test]
fn many_siblings_stay_linear() {
    let dir = std::env::temp_dir().join(format!("rsf-vectors-siblings-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("run")).unwrap();
    let probe = dir.join("run/probe.jsonl");
    let n = 200_000;
    let lines = (1..=n).map(|s| rec(s, "ByteMap.get_Item", 1, true)).chain([rec(0, "ByteQuadtree.UpdateValues", 0, false)]);
    std::fs::write(&probe, lines.map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    let t = std::time::Instant::now();
    extract(&probe, &dir.join("out"), &Options { cap: 10, per_shape: 10 }).unwrap();
    assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
    let v = rsf_vectors::format::load(&dir.join("out/ByteQuadtree.UpdateValues.jsonl")).unwrap();
    assert_eq!(v[0].calls.len() as u64, n);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// sentry-target#67801's shape: the IsValid its pre walk runs (one deeper, right after entry) and
/// its post walk runs (at its depth, written before it).
#[test]
fn snapshot_walk_records_are_no_callees() {
    let dir = std::env::temp_dir().join(format!("rsf-vectors-nesting-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("run")).unwrap();
    let probe = dir.join("run/probe.jsonl");
    let lines = [
        rec(2, "BaseNetworkableEx.IsValid", 2, true),
        rec(3, "BaseNetworkableEx.IsValid", 2, false),
        rec(4, "AutoTurret.ObjectVisible", 2, false),
        rec(5, "AutoTurret.TryGetAttachedWeapon", 2, false),
        rec(6, "BaseNetworkableEx.IsValid", 1, true),
        rec(7, "BaseNetworkableEx.IsValid", 1, false),
        rec(1, "AutoTurret.TargetTick", 1, false),
        rec(0, "AutoTurret.RunScheduledTick", 0, false),
    ];
    std::fs::write(&probe, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    let out = dir.join("out");
    extract(&probe, &out, &Options { cap: 10, per_shape: 10 }).unwrap();
    let tick = rsf_vectors::format::load(&out.join("AutoTurret.TargetTick.jsonl")).unwrap();
    let calls: Vec<&str> = tick[0].calls.iter().map(|c| c.f.as_str()).collect();
    assert_eq!(calls, ["AutoTurret.ObjectVisible", "AutoTurret.TryGetAttachedWeapon"]);
    assert!(!tick[0].partial);
    let outer = rsf_vectors::format::load(&out.join("AutoTurret.RunScheduledTick.jsonl")).unwrap();
    let calls: Vec<&str> = outer[0].calls.iter().map(|c| c.f.as_str()).collect();
    assert_eq!(calls, ["AutoTurret.TargetTick"]);
    std::fs::remove_dir_all(&dir).unwrap();
}
