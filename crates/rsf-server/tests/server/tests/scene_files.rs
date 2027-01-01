//! The small per-world files worked out from the map's prefabs (`world::scene_files`) against vanilla's dumps of the same map:
//! content, bits and order.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::player_water::{OUT, boot_with};
use crate::world::scene_files::derived;

/// Not read by the server, or the dump's own: a pose under the root worked back from the world one, names.
const NOTES: [&str; 14] = [
    "$rootLocalPosition", "$rootLocalRotation", "rootLocalPosition", "rootLocalRotation", "$rootRotation", "rootPosition", "$rootPosition", "$rootScale", "$layer", "$name",
    "name", "displayEnglish", "displayToken", "$index",
];

const STEMS: [(&str, &str); 5] = [("radiation", "scene"), ("monuments", "monuments"), ("safezones", "safeZones"), ("spawnpoints", "boot"), ("powerlinespawns", "spawns")];

/// Numbers as f32 bits: a zero's sign counts.
fn bits(v: &Value) -> Value {
    match v {
        Value::Number(n) => format!("{:08x}", (n.as_f64().unwrap() as f32).to_bits()).into(),
        Value::Array(a) => a.iter().map(bits).collect(),
        Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), bits(v))).collect::<serde_json::Map<_, _>>().into(),
        _ => v.clone(),
    }
}

fn rows(file: &Value, stem: &str, key: &str) -> Vec<Value> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let all: Vec<Value> = match stem {
        "spawnpoints" => list(&file[key]).iter().flat_map(|l| list(&l["points"])).collect(),
        _ => list(&file[key]),
    };
    let mut out: Vec<Value> = all.iter().map(bits).collect();
    if stem == "radiation" {
        // the dump lists every loaded prefab's triggers too, and those of the dungeons spawned by then (their prefab's: `EntityTriggers`)
        out.retain(|r| r["$active"] == true && r["$root"].as_str().is_some_and(|r| r.contains("/autospawn/") || r == "oil_rig_radiation"));
        out.sort_by_key(|r| format!("{} {}", r["$fullPath"], r["$position"]));
    }
    out
}

fn boot(map: &Path, truth: PathBuf) -> crate::Sim {
    boot_with(|c| {
        c.map = map.into();
        c.physx = false;
        c.truth = truth;
    })
}

fn truth() -> PathBuf {
    std::env::var("RSF_STAGED_TRUTH").map_or_else(|_| Path::new(OUT).join("truth/26139947"), Into::into)
}

/// `counts`: radiation triggers, monuments, safe zones, spawn points, power access points of the world.
fn same_as_vanilla(map: &Path, dumps: &Path, world: &str, counts: [usize; 5]) {
    let sim = boot(map, truth());
    let mut report = String::new();
    let mut found = [0; 5];
    for ((stem, key), n) in STEMS.into_iter().zip(&mut found) {
        let dump: Value = serde_json::from_str(&std::fs::read_to_string(dumps.join(format!("{stem}.{world}.json"))).unwrap()).unwrap();
        let ours = derived(sim.world(), stem).expect("needs mapscene.json");
        let (a, b) = (rows(&ours, stem, key), rows(&dump, stem, key));
        *n = b.len();
        if a.len() != b.len() {
            writeln!(report, "{stem}: {} for {}", a.len(), b.len()).unwrap();
        }
        for (i, (o, t)) in a.iter().zip(&b).enumerate() {
            for (k, v) in t.as_object().unwrap().iter().filter(|(k, _)| !NOTES.contains(&k.as_str())) {
                if o.get(k) != Some(v) {
                    writeln!(report, "{stem} {i} {}: {k} {:.160} / {v:.160}", t["$path"], o.get(k).unwrap_or(&Value::Null).to_string()).unwrap();
                }
            }
        }
    }
    if let Ok(dir) = std::env::var("RSF_REPORT") {
        std::fs::write(Path::new(&dir).join(format!("files.{world}.txt")), format!("{report}{found:?}\n")).unwrap();
    }
    assert!(report.is_empty(), "{} lines\n{}", report.lines().count(), report.lines().take(12).collect::<Vec<_>>().join("\n"));
    assert_eq!(found, counts, "radiation, monuments, safe zones, spawn points, power access points in the dump");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn the_small_maps_files_are_vanillas() {
    let out = Path::new(OUT);
    same_as_vanilla(&out.join("m2-26139947/proceduralmap.1000.12345.289.map"), &out.join("truth/26139947"), "1000.12345", [5, 8, 1, 0, 4]);
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn the_big_maps_files_are_vanillas() {
    let out = Path::new(OUT);
    same_as_vanilla(&out.join("m2-26139947-2000/proceduralmap.2000.2026.289.map"), &out.join("truth/26139947"), "2000.2026", [39, 41, 3, 21, 11]);
}

/// `RSF_SCENE_FILES=<dir>`: the dumps of 2000/7 or 4000/7, `RSF_SCENE_MAP` its .map.
#[test]
#[ignore = "needs RSF_SCENE_FILES and RSF_SCENE_MAP"]
fn the_third_maps_files_are_vanillas() {
    let dir = |k: &str| std::env::var(k).map(PathBuf::from).ok();
    let (Some(files), Some(map)) = (dir("RSF_SCENE_FILES"), dir("RSF_SCENE_MAP")) else {
        eprintln!("skipped: RSF_SCENE_FILES or RSF_SCENE_MAP is not set");
        return;
    };
    let name = map.file_name().unwrap().to_str().unwrap();
    let world = name.strip_prefix("proceduralmap.").and_then(|n| n.strip_suffix(".289.map")).unwrap();
    let counts = match world {
        "2000.7" => [29, 44, 4, 9, 14],
        "4000.7" => [114, 131, 8, 43, 145],
        _ => panic!("no counts for {world}"),
    };
    same_as_vanilla(&map, &files, world, counts);
}

/// A server on a map with none of these files, and on one with its monuments alone.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_server_without_the_maps_own_files_has_what_they_hold() {
    let map = Path::new(OUT).join("m2-26139947/proceduralmap.1000.12345.289.map");
    let count = |truth: PathBuf| {
        let mut sim = boot(&map, truth);
        crate::world::monuments::load(sim.world_mut());
        crate::metabolism::radiation::load(sim.world_mut());
        let w = sim.world();
        let zones = &w.resource::<crate::metabolism::radiation::RadiationZones>().0;
        let monuments = w.resource::<crate::world::monuments::Monuments>();
        let safe = w.resource::<crate::world::safe_zones::SafeZones>().0.len();
        let bounds = w.resource::<crate::world::WorldInfo>().valid_bounds.is_some();
        (zones.len(), monuments.obbs.len(), monuments.displayed.len(), safe, bounds)
    };
    let want = count(truth());
    for kept in ["", "monuments"] {
        let dir = std::env::temp_dir().join(format!("rsf-server-{}-scene-files{kept}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let gone = ["radiation", "monuments", "safezones", "spawnpoints", "powerlinespawns", "validbounds"];
        let gone = |name: &str| gone.iter().any(|s| *s != kept && name == format!("{s}.1000.12345.json"));
        for f in std::fs::read_dir(truth()).unwrap().map(Result::unwrap).filter(|f| !gone(&f.file_name().to_string_lossy())) {
            std::os::unix::fs::symlink(std::fs::canonicalize(f.path()).unwrap(), dir.join(f.file_name())).unwrap();
        }
        assert_eq!(count(dir.clone()), want, "radiation, monuments, shown ones, safe zones, bounds with only {kept:?} of its files");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
