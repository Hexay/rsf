//! The map's spawn groups, spawners and puzzle resets worked out from its prefabs (`spawn_group::map_scene`) against
//! vanilla's dump of the same map.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use serde_json::Value;

use super::player_water::{OUT, boot_with};
use crate::spawn_group::map_scene::build;

/// Only one side has them: the dump's root-space pose and live count, the prefab data's own notes.
const NOTES: [&str; 8] = ["$rootLocalPosition", "$rootLocalRotation", "$population", "$registered", "$enabled", "entity", "entityName", "entityPath"];

/// Numbers as f32 bits: a zero's sign counts.
fn bits(v: &Value) -> Value {
    match v {
        Value::Number(n) => format!("{:08x}", (n.as_f64().unwrap() as f32).to_bits()).into(),
        Value::Array(a) => a.iter().map(bits).collect(),
        Value::Object(o) => o.iter().filter(|(k, _)| !NOTES.contains(&k.as_str())).map(|(k, v)| (k.clone(), bits(v))).collect::<serde_json::Map<_, _>>().into(),
        _ => v.clone(),
    }
}

/// `fresh`: the dump's boot loaded no save; `handlers`: the dump names each link's `$handlerIndex` (the small map's doesn't).
fn rows(file: &Value, key: &str, fresh: bool, handlers: bool) -> BTreeMap<String, Vec<Value>> {
    let mut out: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for v in file[key].as_array().unwrap() {
        let root = v["$root"].as_str().unwrap();
        let scene = root.starts_with("assets/bundled/prefabs/autospawn/");
        // a dwelling a group spawned brings its own reset, below its entity; the lab's WakeTrigger is made in code
        let carried = key == "puzzles" && !v["$entity"].is_null();
        if !(scene || carried) || v["$active"] != true || v["$registered"] == false || v["$name"] == "WakeTrigger" {
            continue;
        }
        let mut v = bits(v);
        // a point can be switched off after Awake took it; the nav mesh is named by its root
        for p in v.get_mut("$points").and_then(Value::as_array_mut).into_iter().flatten() {
            p["$active"] = Value::Null;
        }
        v["monumentNavMesh"] = Value::Null;
        if !scene {
            // by its scene name on a fresh start, by its prefab's path after a load: `data::parse` reads what follows
            v["$path"] = v["$path"].as_str().unwrap()[root.len()..].into();
            (v["$root"], v["$name"]) = (Value::Null, Value::Null);
            if !fresh {
                // the installed dumps booted a save: these stand at its euler angles, made from the entity's own prefab
                // without what the map prefab set on them
                for k in ["$rotation", "minimumHeightOffset", "$origin", "$resetWorld", "respawnGroups", "resetObjects", "resetEnts", "playerDetectionOrigin"] {
                    v[k] = Value::Null;
                }
            }
        }
        if key == "puzzles" {
            let handler = |i: usize| if handlers { v["$spawnGroupHandlers"][i].clone() } else { Value::Null };
            let mut near: Vec<Value> = v["$spawnGroups"].as_array().unwrap().iter().enumerate().map(|(i, p)| Value::from(vec![p.clone(), handler(i)])).collect();
            // TODO(exact): the overlaps' own order
            near.sort_by_key(Value::to_string);
            if let Some(a) = v.get_mut("$resetObjects").and_then(Value::as_array_mut) {
                a.sort_by_key(Value::to_string);
            }
            v["$spawnGroups"] = near.into();
            v["$spawnGroupHandlers"] = Value::Null;
        }
        out.entry(format!("{}@{}", v["$path"], v["$position"])).or_default().push(v);
    }
    for v in out.values_mut() {
        // two resets can share a place: by their whole content
        v.sort_by_key(|v| (v["$handlerIndex"].to_string(), v.to_string()));
    }
    out
}

/// Where two values differ, down to the field.
fn unlike(ours: &Value, vanilla: &Value) -> Vec<String> {
    let at = |k: &str, a: Option<&Value>, b: Option<&Value>| unlike(a.unwrap_or(&Value::Null), b.unwrap_or(&Value::Null)).into_iter().map(|x| format!("{k}.{x}")).collect::<Vec<_>>();
    match (ours, vanilla) {
        (a, b) if a == b => Vec::new(),
        (Value::Object(a), Value::Object(b)) => {
            let keys: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
            keys.into_iter().flat_map(|k| at(k, a.get(k), b.get(k))).collect()
        }
        (Value::Array(a), Value::Array(b)) => (0..a.len().max(b.len())).flat_map(|i| at(&i.to_string(), a.get(i), b.get(i))).collect(),
        (a, b) => vec![format!(" {:.200} / {:.200}", a.to_string(), b.to_string())],
    }
}

/// `RSF_SCENE_DUMP=<dir>/<size>.<seed>`: another dump (its .map beside it) in place of the big map's.
fn same_as_vanilla(map: &str, dump: &str, counts: [usize; 5]) {
    let other = std::env::var("RSF_SCENE_DUMP").ok().and_then(|d| d.rsplit_once('/').map(|(a, b)| (format!("{a}/proceduralmap.{b}.289.map"), format!("{a}/spawngroups.{b}.json"))));
    let (map, dump) = other.as_ref().map_or((map, dump), |(m, d)| (m.as_str(), d.as_str()));
    let sim = boot_with(|c| {
        c.map = Path::new(OUT).join(map);
        c.physx = false;
        if let Ok(t) = std::env::var("RSF_STAGED_TRUTH") {
            c.truth = t.into();
        }
    });
    let vanilla: Value = serde_json::from_str(&std::fs::read_to_string(Path::new(OUT).join(dump)).unwrap()).unwrap();
    let ours = build(sim.world(), sim.world().resource()).expect("needs mapscene.json");
    let mut report = String::new();
    let handlers = vanilla["puzzles"][0].get("$spawnGroupHandlers").is_some();
    let mut found = [0; 5];
    for (key, n) in ["groups", "individuals", "puzzles", "boats", "wakes"].into_iter().zip(&mut found) {
        let (mut a, b) = (rows(&ours, key, other.is_some(), handlers), rows(&vanilla, key, other.is_some(), handlers));
        *n = b.values().map(Vec::len).sum();
        for (k, theirs) in &b {
            let mine = a.remove(k).unwrap_or_default();
            if mine.len() != theirs.len() {
                writeln!(report, "{key}: {} for {} {k}", mine.len(), theirs.len()).unwrap();
            }
            for (o, t) in mine.iter().zip(theirs) {
                for off in unlike(o, t) {
                    writeln!(report, "{key} {}: {off}", t["$path"]).unwrap();
                }
            }
        }
        for k in a.keys() {
            writeln!(report, "{key}: over {k}").unwrap();
        }
    }
    if let Ok(dir) = std::env::var("RSF_REPORT") {
        std::fs::write(Path::new(&dir).join(format!("scene{}.txt", counts[0])), format!("{report}{found:?}\n")).unwrap();
    }
    assert!(report.is_empty(), "{} lines\n{}", report.lines().count(), report.lines().take(5).map(|l| format!("{l:.500}")).collect::<Vec<_>>().join("\n"));
    assert_eq!(found, counts, "groups, individuals, puzzles, boats, wakes in the dump");
}

/// The server itself on a map whose spawngroups file is gone: the terrain is no resource yet when the groups load.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_server_without_the_maps_own_dump_has_its_groups() {
    let truth = std::env::var("RSF_STAGED_TRUTH").map_or_else(|_| Path::new(OUT).join("truth/26139947"), Into::into);
    let dir = std::env::temp_dir().join(format!("rsf-server-{}-map-scene", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in std::fs::read_dir(&truth).unwrap().map(Result::unwrap).filter(|f| f.file_name() != "spawngroups.1000.12345.json") {
        std::os::unix::fs::symlink(std::fs::canonicalize(f.path()).unwrap(), dir.join(f.file_name())).unwrap();
    }
    let sim = boot_with(|c| {
        c.physx = false;
        c.truth = dir.clone();
    });
    let s = sim.world().resource::<crate::spawn_group::SpawnGroups>();
    assert_eq!((s.live.len(), s.individuals.len(), s.boats.len()), (95, 9, 1));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn the_big_maps_spawn_groups_are_vanillas() {
    same_as_vanilla("m2-26139947-2000/proceduralmap.2000.2026.289.map", "truth/26139947/spawngroups.2000.2026.json", [244, 47, 72, 1, 52]);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn the_small_maps_spawn_groups_are_vanillas() {
    same_as_vanilla("m2-26139947/proceduralmap.1000.12345.289.map", "truth/26139947/spawngroups.1000.12345.json", [95, 9, 24, 1, 9]);
}
