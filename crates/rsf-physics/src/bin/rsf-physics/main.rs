//! rsf-physics — bake a prefab collider library from a game install, and load-test a world.
//!
//!   rsf-physics bake --install <dir> --map <f.map> --stringpool <stringpool.json> --out <colliders.bin>
//!                    [--build <id>] [--entity-prefixes <path prefix,…>]
//!                    [--entity-suffixes <path suffix,…>] [--no-map-prefabs]
//!                    [--item-world-models <truth items.json>]  (every world model an item names)
//!                    [--entities <truth entities.json> [--skip-prefixes <path prefix,…>]]
//!                    [--scene [<other.map>=]<scene dump>]…  (world-generation meshes per map)
//!                    [--door-poses <truth doorposes.json>]  (open-state door chains, .door sidecar)
//!                    [--bones <truth bones.json>]  (FindBoneID's bone parts, .bone sidecar)
//!                    [--target-poses <truth targetposes.json>]  (knocked-down target chains, .targ sidecar)
//!                    [--door-sweeps <truth doorsweeps.json>]  (door swing samples, .dswp sidecar)
//!                    [--crane-poses <truth craneposes.json>]  (magnet crane fixed-step poses, .crn sidecar)
//!   rsf-physics toggles --install <dir> --library <colliders.bin> --components <truth components.json> --out <f.togl>
//!   rsf-physics bench --map <f.map> --library <colliders.bin> [--rays N] [--seed S]
//!   rsf-physics sample --map <f.map> --library <colliders.bin> --out <probes.bin> [--rays N] [--siege]
//!   rsf-physics compare --map <f.map> --library <colliders.bin> --probes <probes.bin> --answers <answers.bin> [--dump <tsv>]
//!   rsf-physics list --library <colliders.bin> --stringpool <stringpool.json> [--prefix <path>]
//!   rsf-physics probe --map <f.map> --library <colliders.bin> --from x,y,z --dir x,y,z [--len L] [--mask M]
//!   rsf-physics coast --map <f.map> --library <colliders.bin> --at x,z [--radius R] [--clear C] [--count N]
//!   rsf-physics flats --map <f.map> --library <colliders.bin> --at x,z [--radius R] [--side S] [--count N]
//!   rsf-physics sweep-check < queries  (mesh sphere sweeps, hex f32 lines: sweep_check.rs)
//!   rsf-physics box-sweep-check --oracle <physx_oracle> [--n N] [--seed S]   (box_check.rs)
//!   rsf-physics force-check --oracle <physx_oracle> [--n N] [--seed S]       (force_check.rs)
//!   rsf-physics closest-check --oracle <physx_oracle> [--n N] [--seed S]     (closest_check.rs)
//!   rsf-physics body-check --oracle <physx_oracle> [--n N] [--seed S]        (body_check.rs)
//!   rsf-physics mass-check --oracle <physx_oracle> [--n N] [--lines FILE]    (mass_check.rs)
//!   rsf-physics pose-check --oracle <physx_oracle> [--n N] [--lines FILE]    (pose_check.rs)
//!   rsf-physics terrain-sweep-check --oracle <physx_oracle> --samples F --terrain F --map M … (terrain_check.rs)
//!   rsf-physics terrain-ray-check --oracle <physx_oracle> --map M --field <stem> [--rays F] [--n N]  (ray_check.rs)
//!   rsf-physics pruner-check --oracle <physx_oracle> --pruner <dump> [--n N]   (pruner_check.rs)
//!   rsf-physics b2-check --oracle <physx_oracle> [--seeds N] [--ops N]          (b2_check.rs)
//!   compare / probe take `--pruner <dump>`: vanilla's static pruner tree (tools/truth PxPruner.cs)

mod b2_check;
mod bench;
mod body_check;
mod mass_check;
mod pose_check;
mod bounds_check;
mod box_check;
mod closest_check;
mod coast;
mod collpose_check;
mod compare;
mod flats;
mod force_check;
mod libdiff;
mod list;
mod oracle;
mod oracle_lines;
mod probe;
mod pruner_check;
mod ray_check;
mod report;
mod sweep_check;
mod terrain_check;
mod toggles;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use rsf_physics::library::{BakeInput, ColliderLibrary, bake, read_stringpool};

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let result = match argv.first().map(String::as_str) {
        Some("bake") => run_bake(&argv),
        Some("toggles") => toggles::run(&argv),
        Some("bench") => bench::run(&argv),
        Some("sample") => bench::sample(&argv),
        Some("compare") => compare::compare(&argv),
        Some("collpose-check") => collpose_check::run(&argv),
        Some("list") => list::run(&argv),
        Some("libdiff") => libdiff::run(&argv),
        Some("probe") => probe::run(&argv),
        Some("coast") => coast::run(&argv),
        Some("flats") => flats::run(&argv),
        Some("sweep-check") => sweep_check::run(),
        Some("box-sweep-check") => box_check::run(&argv),
        Some("bounds-check") => bounds_check::run(&argv),
        Some("force-check") => force_check::run(&argv),
        Some("closest-check") => closest_check::run(&argv),
        Some("body-check") => body_check::run(&argv),
        Some("mass-check") => mass_check::run(&argv),
        Some("pose-check") => pose_check::run(&argv),
        Some("terrain-sweep-check") => terrain_check::run(&argv),
        Some("terrain-ray-check") => ray_check::run(&argv),
        Some("pruner-check") => pruner_check::run(&argv),
        Some("b2-check") => b2_check::run(&argv),
        _ => {
            Err("usage: rsf-physics <bake|bench|sample> … (see src/bin/rsf-physics/main.rs)".into())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

pub(crate) fn flag(argv: &[String], name: &str) -> Option<String> {
    argv.iter()
        .position(|s| s == name)
        .and_then(|i| argv.get(i + 1))
        .cloned()
}

pub(crate) fn required(argv: &[String], name: &str) -> Result<String, String> {
    flag(argv, name).ok_or_else(|| format!("{name} is required"))
}

pub(crate) fn load_map(path: &str) -> Result<rsf_map::Map, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    rsf_map::parse(&bytes).map_err(|e| format!("{path}: {e}"))
}

/// `--pruner <dump>`: vanilla's static pruner tree (tools/truth `PxPruner.cs`) for `world`.
pub(crate) fn load_tree(argv: &[String], world: &mut rsf_physics::PhysicsWorld) -> Result<(), String> {
    let Some(path) = flag(argv, "--pruner") else { return Ok(()) };
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let s = world.set_static_tree(&text)?;
    eprintln!("pruner {path}: {} leaves, {} matched, {} skipped, {} unmatched; {} statics outside", s.leaves, s.matched, s.skipped, s.unmatched, s.statics_outside);
    Ok(())
}

pub(crate) fn load_library(path: &str) -> Result<ColliderLibrary, String> {
    ColliderLibrary::load(Path::new(path)).map_err(|e| format!("{path}: {e}"))
}

/// The bundles that hold placeable prefabs: every `shared/*.bundle` but the preloads, and `maps/`.
fn prefab_bundles(install: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for dir in ["Bundles/shared", "Bundles/maps"] {
        let entries = std::fs::read_dir(install.join(dir))
            .map_err(|e| format!("{}: {e}", install.join(dir).display()))?;
        let mut found: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|x| x == "bundle")
                    && !p.to_string_lossy().contains(".preload.")
            })
            .collect();
        found.sort();
        out.extend(found);
    }
    Ok(out)
}

/// Every `"prefabID": N` of the truth dump's entities.json: the networked entity prefabs.
fn entity_ids(path: &str) -> Result<Vec<u32>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    Ok(text
        .split("\"prefabID\":")
        .skip(1)
        .filter_map(|rest| {
            let digits: String = rest.trim_start().chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect())
}

/// Every world model items.json names (`worldModelPrefab`, each `worldModelOverrides[].worldModel`),
/// as stringpool ids; a path the pool lacks is an error.
fn item_world_models(path: &str, pool: &std::collections::HashMap<u32, String>) -> Result<Vec<u32>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let items: Vec<serde_json::Value> = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let by_path: std::collections::HashMap<String, u32> = pool.iter().map(|(id, p)| (p.to_lowercase(), *id)).collect();
    let mut wanted: Vec<&str> = Vec::new();
    for i in &items {
        wanted.extend(i.get("worldModelPrefab").and_then(|v| v.as_str()));
        let overrides = i.get("worldModelOverrides").and_then(|v| v.as_array()).into_iter().flatten();
        wanted.extend(overrides.filter_map(|o| o.get("worldModel")?.as_str()));
    }
    let mut ids: Vec<u32> = wanted
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(|p| by_path.get(&p.to_lowercase()).copied().ok_or_else(|| format!("{path}: world model {p} is not in the stringpool")))
        .collect::<Result<_, _>>()?;
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

/// `World.Seed` from a procedural map's file name, `proceduralmap.<size>.<seed>.<protocol>.map`.
fn map_seed(path: &str) -> Option<u32> {
    let name = std::path::Path::new(path).file_name()?.to_str()?;
    let parts: Vec<&str> = name.split('.').collect();
    match parts.as_slice() {
        ["proceduralmap", _, seed, _, "map"] => seed.parse().ok(),
        _ => None,
    }
}

fn builtin_meshes(install: &Path) -> Result<Vec<rsf_assets::builtin::BuiltinMesh>, String> {
    let path = rsf_assets::builtin::default_resources(&install.join("RustDedicated_Data"));
    let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let meshes = rsf_assets::builtin::meshes(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    let names: Vec<String> = meshes.iter().map(|m| format!("{}#{}", m.name, m.path_id)).collect();
    println!("built-in      {}", names.join(" "));
    Ok(meshes)
}

fn run_bake(argv: &[String]) -> Result<(), String> {
    let install = PathBuf::from(required(argv, "--install")?);
    let map = load_map(&required(argv, "--map")?)?;
    let pool = required(argv, "--stringpool")?;
    let out = PathBuf::from(required(argv, "--out")?);
    let build = flag(argv, "--build").unwrap_or_else(|| {
        let name = install
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        name.rsplit('-').next().unwrap_or_default().to_string()
    });
    let paths =
        read_stringpool(&std::fs::read_to_string(&pool).map_err(|e| format!("{pool}: {e}"))?)
            .map_err(|e| e.to_string())?;
    let bundles = prefab_bundles(&install)?;
    let mut ids: Vec<u32> = if argv.iter().any(|a| a == "--no-map-prefabs") {
        Vec::new()
    } else {
        map.world.prefabs.iter().map(|p| p.id).collect()
    };
    if let Some(suffixes) = flag(argv, "--entity-suffixes") {
        let suffixes: Vec<String> = suffixes.split(',').map(str::to_lowercase).collect();
        ids.extend(paths.iter().filter_map(|(id, p)| suffixes.iter().any(|x| p.to_lowercase().ends_with(x)).then_some(*id)));
    }
    if let Some(items) = flag(argv, "--item-world-models") {
        ids.extend(item_world_models(&items, &paths)?);
    }
    // Entity prefabs the server spawns at runtime (resource nodes, collectibles, loot): their
    // colliders become dynamic colliders, so they are baked by path prefix, not from the map.
    if let Some(prefixes) = flag(argv, "--entity-prefixes") {
        let prefixes: Vec<String> = prefixes.split(',').map(str::to_lowercase).collect();
        ids.extend(paths.iter().filter_map(|(id, p)| {
            let p = p.to_lowercase();
            (p.ends_with(".prefab") && prefixes.iter().any(|x| p.starts_with(x))).then_some(*id)
        }));
    }
    if let Some(list) = flag(argv, "--entities") {
        let skip: Vec<String> = flag(argv, "--skip-prefixes")
            .map(|s| s.split(',').map(str::to_lowercase).collect())
            .unwrap_or_default();
        let skipped = |id: &u32| {
            paths
                .get(id)
                .is_some_and(|p| skip.iter().any(|x| p.to_lowercase().starts_with(x)))
        };
        ids.extend(entity_ids(&list)?.into_iter().filter(|id| !skipped(id)));
    }
    // `ServerGib` prefabs (path substrings) baked as their gib source's pieces (rsf-server `Kind::Gib`).
    let gib_sources: std::collections::HashSet<u32> = flag(argv, "--gib-sources").map_or_else(Default::default, |s| {
        let keys: Vec<String> = s.split(',').map(str::to_lowercase).collect();
        paths.iter().filter(|(_, p)| keys.iter().any(|k| p.to_lowercase().contains(k.as_str()))).map(|(id, _)| *id).collect()
    });
    ids.extend(gib_sources.iter().copied());
    for b in &bundles {
        println!("bundle        {}", b.display());
    }
    let started = Instant::now();
    let text = |f: &str| flag(argv, f).map(|p| std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))).transpose();
    let input = BakeInput {
        build,
        bundles,
        paths,
        ids,
        gib_sources,
        door_poses: text("--door-poses")?,
        bones: text("--bones")?,
        target_poses: text("--target-poses")?,
        door_sweeps: text("--door-sweeps")?,
        crane_poses: text("--crane-poses")?,
        // --no-builtin-meshes: what the built-ins add (libdiff against a bake without them)
        builtin_meshes: if argv.iter().any(|a| a == "--no-builtin-meshes") { Vec::new() } else { builtin_meshes(&install)? },
    };
    let (library, r) = bake(&input).map_err(|e| e.to_string())?;
    println!("baked in      {:.1} s", started.elapsed().as_secs_f64());
    report::print(&r, &input.paths);
    let mut library = library;
    let seed = |library: &mut rsf_physics::library::ColliderLibrary, path: &str, key: u64| match map_seed(path) {
        Some(s) => {
            library.set_world_seed(key, s);
            println!("seed          {s} for {path}");
        }
        None => println!("seed          none in the name {path}: its destroying components won't run"),
    };
    let main_map = required(argv, "--map")?;
    seed(&mut library, &main_map, rsf_physics::library::map_key(&map));
    for (i, arg) in argv.iter().enumerate().filter(|(_, a)| *a == "--scene") {
        let value = argv.get(i + 1).ok_or_else(|| format!("{arg} needs [<map>=]<dump>"))?;
        let key = match value.split_once('=') {
            Some((m, _)) => {
                let key = rsf_physics::library::map_key(&load_map(m)?);
                seed(&mut library, m, key);
                key
            }
            None => rsf_physics::library::map_key(&map),
        };
        let scene = value.split_once('=').map_or(value.as_str(), |(_, d)| d);
        let text = std::fs::read_to_string(scene).map_err(|e| format!("{scene}: {e}"))?;
        let s = rsf_physics::library::import_scene(&mut library, &text, key).map_err(|e| e.to_string())?;
        println!(
            "world         {} generated meshes ({} triangles, {} broken) from {} scene lines, map {key:016x}",
            s.world_meshes, s.triangles, s.broken, s.lines
        );
    }
    library
        .save(&out)
        .map_err(|e| format!("{}: {e}", out.display()))?;
    println!("wrote         {} (build {})", out.display(), library.build);
    Ok(())
}
