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

/// A record's value encoding reaches its vector; one without the key is the old encoding.
#[test]
fn the_encoding_is_kept() {
    let dir = std::env::temp_dir().join(format!("rsf-vectors-enc-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("run")).unwrap();
    let probe = dir.join("run/probe.jsonl");
    let mut new = rec(1, "Door.IsOpen", 0, false);
    new["enc"] = json!(3);
    new["map"] = json!({"size": 2000, "seed": 2026, "level": "Procedural Map"});
    std::fs::write(&probe, format!("{}\n{new}\n", rec(0, "Door.IsOpen", 0, false))).unwrap();
    extract(&probe, &dir.join("out"), &Options { cap: 10, per_shape: 10, map: None, around: false }).unwrap();
    let v = rsf_vectors::format::load(&dir.join("out/Door.IsOpen.jsonl")).unwrap();
    assert_eq!(v.iter().map(|v| v.enc).collect::<Vec<_>>(), [0, 3]);
    assert_eq!(v.iter().map(|v| v.map.as_ref().map(|m| (m.size, m.seed))).collect::<Vec<_>>(), [None, Some((2000, 2026))]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A light record (a callee past its own limit) completes its caller's calls and is no vector itself.
#[test]
fn light_records_are_callees_only() {
    let dir = std::env::temp_dir().join(format!("rsf-vectors-light-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("run")).unwrap();
    let probe = dir.join("run/probe.jsonl");
    let light = |seq: u64, f: &str| json!({"seq": seq, "fn": f, "depth": 1, "enc": 3, "light": true, "ent": 7, "v": {"ret": true}, "out": {"res": 5}, "post": {"rng": [1, 2, 3, 4]}});
    let lines = [
        rec(2, "Door.Deeper", 2, true),
        light(1, "Door.IsOpen"),
        rec(0, "Door.Toggle", 0, false),
        // an overload forwarding to its namesake
        {
            let mut inner = light(4, "Door.Open");
            inner["v"] = json!({});
            inner
        },
        rec(3, "Door.Open", 0, false),
    ];
    std::fs::write(&probe, lines.map(|l| format!("{l}\n")).concat()).unwrap();
    let sum = extract(&probe, &dir.join("out"), &Options { cap: 10, per_shape: 10, map: None, around: false }).unwrap();
    assert_eq!(sum.per_fn.keys().collect::<Vec<_>>(), ["Door.Open", "Door.Toggle"]);
    let v = &rsf_vectors::format::load(&dir.join("out/Door.Toggle.jsonl")).unwrap()[0];
    assert!(!v.partial && v.calls[0].light && !v.calls[0].threw);
    assert_eq!(v.calls[0].out["res"], 5);
    assert_eq!((v.calls.len(), &v.calls[0].ret, v.calls[0].rng), (1, &Some(json!(true)), Some([1, 2, 3, 4])));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A path of another type is no field of the vector; a value the tap couldn't record stays marked in the file and
/// loads as lost (rsf_vectors::lost).
#[test]
fn another_types_paths_are_dropped() {
    let dir = std::env::temp_dir().join(format!("rsf-vectors-foreign-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("run")).unwrap();
    let probe = dir.join("run/probe.jsonl");
    let lost = |why: &str| json!({"$unrecorded": "AutoTurret", "why": why});
    let mut r = rec(0, "Door.IsOpen", 0, false);
    for s in ["pre", "post"] {
        r[s]["nodes"][0]["v"] = json!({"train.disposed": lost("no member train"), "target.gone": lost("no member gone"), "target": lost("no net id"), "a": 1});
    }
    std::fs::write(&probe, format!("{r}\n")).unwrap();
    extract(&probe, &dir.join("out"), &Options { cap: 10, per_shape: 10, map: None, around: false }).unwrap();
    let raw: Value = serde_json::from_str(std::fs::read_to_string(dir.join("out/Door.IsOpen.jsonl")).unwrap().lines().next().unwrap()).unwrap();
    assert_eq!(raw["pre"]["nodes"][0]["v"].as_object().unwrap().keys().collect::<Vec<_>>(), ["a", "target", "target.gone"]);
    let v = rsf_vectors::format::load(&dir.join("out/Door.IsOpen.jsonl")).unwrap();
    assert_eq!(v[0].pre.nodes[0].v.keys().collect::<Vec<_>>(), ["a"]);
    assert_eq!(v[0].lost.iter().map(|l| l.key.as_str()).collect::<Vec<_>>(), ["target", "target.gone"]);
    std::fs::remove_dir_all(&dir).unwrap();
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
    extract(&probe, &dir.join("out"), &Options { cap: 10, per_shape: 10, map: None, around: false }).unwrap();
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
    extract(&probe, &out, &Options { cap: 10, per_shape: 10, map: None, around: false }).unwrap();
    let tick = rsf_vectors::format::load(&out.join("AutoTurret.TargetTick.jsonl")).unwrap();
    let calls: Vec<&str> = tick[0].calls.iter().map(|c| c.f.as_str()).collect();
    assert_eq!(calls, ["AutoTurret.ObjectVisible", "AutoTurret.TryGetAttachedWeapon"]);
    assert!(!tick[0].partial);
    let outer = rsf_vectors::format::load(&out.join("AutoTurret.RunScheduledTick.jsonl")).unwrap();
    let calls: Vec<&str> = outer[0].calls.iter().map(|c| c.f.as_str()).collect();
    assert_eq!(calls, ["AutoTurret.TargetTick"]);
    std::fs::remove_dir_all(&dir).unwrap();
}
