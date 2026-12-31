//! The map's entities worked out from its prefabs (`entity::map_prefabs`) against what vanilla's boot of the same map found.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use serde::Deserialize;

use super::player_water::{OUT, boot_with};
use crate::entity::map_prefabs::find;
use crate::entity::map_spawn::Rec;

#[derive(Deserialize)]
struct Dump {
    entities: Vec<Rec>,
}

fn by_key(list: Vec<Rec>) -> BTreeMap<String, Vec<Rec>> {
    let mut out: BTreeMap<String, Vec<Rec>> = BTreeMap::new();
    for r in list {
        out.entry(r.key.clone()).or_default().push(r);
    }
    out
}

/// What two records of one key disagree on; flags only as far as the spawn reads them (a card reader's level).
fn unlike(ours: &Rec, vanilla: &Rec) -> Vec<String> {
    let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    let mut out = Vec::new();
    let mut check = |same: bool, what: String| {
        if !same {
            out.push(what);
        }
    };
    check(ours.prefab_id == vanilla.prefab_id, "prefab".into());
    check(ours.scale.map(|s| bits(&s)) == vanilla.scale.map(|s| bits(&s)), format!("scale {:?} / {:?}", ours.scale, vanilla.scale));
    check((ours.kept, &ours.skip) == (vanilla.kept, &vanilla.skip), format!("kept, skip {} {:?}", ours.kept, ours.skip));
    let wires = |r: &Rec| r.io_outputs.iter().map(|w| (w.slot, w.to.clone(), w.to_slot)).collect::<Vec<_>>();
    // MicrophoneStand.PostMapEntitySpawn wires the speakers: the dump reads them after it
    let own = !vanilla.key.contains("/connectedspeaker.");
    check(!own || wires(ours) == wires(vanilla), format!("wires {:?} / {:?}", wires(ours), wires(vanilla)));
    // a launch point without a target is gone before the dump reads its name
    let named = vanilla.go_path.is_some() || !vanilla.key.contains("zipline");
    check(!named || ours.go_path == vanilla.go_path, format!("name {:?} / {:?}", ours.go_path, vanilla.go_path));
    check(ours.vending_orders == vanilla.vending_orders && ours.translation_token == vanilla.translation_token, "shop".into());
    check(ours.io_slots == vanilla.io_slots, "slots".into());
    if ours.key.contains("cardreader") {
        let level = |r: &Rec| crate::entity::init_flags::ACCESS_LEVELS.map(|f| r.flags & f != 0);
        check(level(ours) == level(vanilla), format!("level {:?} / {:?}", level(ours), level(vanilla)));
    }
    out
}

/// `inexact`: how many poses are still some bits off.
fn same_as_vanilla(map: &str, dump: &str, count: usize, inexact: usize) {
    let sim = boot_with(|c| {
        c.map = Path::new(OUT).join(map);
        c.physx = false;
        if let Ok(t) = std::env::var("RSF_STAGED_TRUTH") {
            c.truth = t.into();
        }
    });
    let vanilla: Dump = serde_json::from_str(&std::fs::read_to_string(Path::new(OUT).join(dump)).unwrap()).unwrap();
    assert_eq!(vanilla.entities.len(), count);
    let ours = find(sim.world()).expect("needs mapprefabs.json");
    assert!(ours.is_sorted_by(|a, b| a.key <= b.key));
    if let Ok(file) = std::env::var("RSF_MAPDOORS") {
        // tools/truth `mapdoors.<size>.<seed>.json`: where Instantiate put them, before their Animator's first frame
        let doors: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let hex = |v: &[f32]| v.iter().map(|x| format!("{:08x}", x.to_bits())).collect::<Vec<_>>();
        let all: std::collections::HashSet<_> = ours.iter().map(|r| (hex(&r.pos), hex(&r.rot))).collect();
        let list = |v: &serde_json::Value| serde_json::from_value::<Vec<String>>(v.clone()).unwrap();
        let moving = doors["doors"].as_array().unwrap().iter().filter(|d| d["spawned"].is_object() && d["animators"][0]["applyRootMotion"] == true);
        let (at, off): (Vec<_>, Vec<_>) = moving.partition(|d| all.contains(&(list(&d["placed"]["position"]), list(&d["placed"]["rotation"]))));
        assert!(off.is_empty() && !at.is_empty(), "{} of {} stand elsewhere: {}", off.len(), at.len() + off.len(), off[0]["placed"]);
    }
    let (n, mut ours, mut vanilla) = (ours.len(), by_key(ours), by_key(vanilla.entities));
    let mut report = String::new();
    let mut moved = 0;
    let keys: Vec<String> = ours.keys().filter(|k| !vanilla.contains_key(*k)).cloned().collect();
    for k in keys {
        let mine = ours.remove(&k).unwrap();
        let near = vanilla.iter().find(|(v, t)| !ours.contains_key(*v) && t[0].prefab_id == mine[0].prefab_id && apart(&t[0], &mine[0]) < 0.001);
        let Some(v) = near.map(|(v, _)| v.clone()) else {
            writeln!(report, "over {k} {:?}", mine[0].go_path).unwrap();
            continue;
        };
        moved += 1;
        ours.insert(v, mine);
    }
    for (k, v) in &mut vanilla {
        let Some(mine) = ours.get_mut(k).filter(|m| m.len() == v.len()) else {
            writeln!(report, "short {} {k} {:?}", v.len(), v[0].go_path).unwrap();
            continue;
        };
        // two at one place: vanilla's order is FindObjectsByType's own
        mine.sort_by(|a, b| a.go_path.cmp(&b.go_path));
        v.sort_by(|a, b| a.go_path.cmp(&b.go_path));
        for (o, t) in mine.iter().zip(v) {
            let off = unlike(o, t);
            if !off.is_empty() {
                writeln!(report, "off {k}: {}", off.join("; ")).unwrap();
            }
            moved += usize::from(o.key == t.key && o.rot.map(f32::to_bits) != t.rot.map(f32::to_bits));
        }
    }
    if let Ok(dir) = std::env::var("RSF_REPORT") {
        std::fs::write(Path::new(&dir).join(format!("{count}.txt")), format!("{report}{moved} moved\n")).unwrap();
    }
    assert!(report.is_empty(), "{n} for {count}, {} lines\n{}", report.lines().count(), report.lines().take(6).collect::<Vec<_>>().join("\n"));
    // TODO(exact): elevator, vent and bunker hatch doors: their Animator's root motion writes the pose each frame until the
    // map entities spawn, so the bits hang on vanilla's frame count: 6 of 71 differ between two vanilla boots of the big map
    assert_eq!(moved, inexact, "entities whose pose bits differ");
}

fn apart(a: &Rec, b: &Rec) -> f32 {
    a.pos.iter().zip(b.pos).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn the_big_maps_entities_are_vanillas() {
    same_as_vanilla("m2-26139947-2000/proceduralmap.2000.2026.289.map", "truth/26139947/mapspawn.2000.2026.json", 1201, 34);
}

#[test]
#[ignore = "needs out/m2-26139947,out/truth/26139947 and out/physics/26139947"]
fn the_small_maps_entities_are_vanillas() {
    same_as_vanilla("m2-26139947/proceduralmap.1000.12345.289.map", "truth/26139947/mapspawn.1000.12345.json", 399, 6);
}
