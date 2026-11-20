//! rsf-physics — bake a prefab collider library from a game install, and load-test a world.
//!
//!   rsf-physics bake --install <dir> --map <f.map> --stringpool <stringpool.json> --out <colliders.bin>
//!                    [--build <id>] [--entity-prefixes <path prefix,…>]
//!                    [--entity-suffixes <path suffix,…>] [--no-map-prefabs]
//!                    [--entities <truth entities.json> [--skip-prefixes <path prefix,…>]]
//!                    [--scene [<other.map>=]<scene dump>]…  (world-generation meshes per map)
//!                    [--door-poses <truth doorposes.json>]  (open-state door chains, .door sidecar)
//!                    [--bones <truth bones.json>]  (FindBoneID's bone parts, .bone sidecar)
//!                    [--target-poses <truth targetposes.json>]  (knocked-down target chains, .targ sidecar)
//!   rsf-physics bench --map <f.map> --library <colliders.bin> [--rays N] [--seed S]
//!   rsf-physics sample --map <f.map> --library <colliders.bin> --out <probes.bin> [--rays N] [--siege]
//!   rsf-physics compare --map <f.map> --library <colliders.bin> --probes <probes.bin> --answers <answers.bin> [--dump <tsv>]
//!   rsf-physics list --library <colliders.bin> --stringpool <stringpool.json> [--prefix <path>]
//!   rsf-physics probe --map <f.map> --library <colliders.bin> --from x,y,z --dir x,y,z [--len L] [--mask M]
//!   rsf-physics coast --map <f.map> --library <colliders.bin> --at x,z [--radius R] [--clear C] [--count N]
//!   rsf-physics sweep-check < queries   (mesh sphere sweeps, hex f32 lines: sweep_check.rs)
//!   rsf-physics box-sweep-check --oracle <physx_oracle> [--n N] [--seed S]   (box_check.rs)
//!   rsf-physics terrain-sweep-check --oracle <physx_oracle> --samples F --terrain F --map M … (terrain_check.rs)
//!   rsf-physics pruner-check --oracle <physx_oracle> --pruner <dump> [--n N]   (pruner_check.rs)
//!   compare / probe take `--pruner <dump>`: vanilla's static pruner tree (tools/truth PxPruner.cs)

mod bench;
mod box_check;
mod coast;
mod compare;
mod libdiff;
mod list;
mod oracle;
mod probe;
mod pruner_check;
mod sweep_check;
mod terrain_check;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use rsf_physics::library::{BakeInput, ColliderLibrary, bake, read_stringpool};

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let result = match argv.first().map(String::as_str) {
        Some("bake") => run_bake(&argv),
        Some("bench") => bench::run(&argv),
        Some("sample") => bench::sample(&argv),
        Some("compare") => compare::compare(&argv),
        Some("list") => list::run(&argv),
        Some("libdiff") => libdiff::run(&argv),
        Some("probe") => probe::run(&argv),
        Some("coast") => coast::run(&argv),
        Some("sweep-check") => sweep_check::run(),
        Some("box-sweep-check") => box_check::run(&argv),
        Some("terrain-sweep-check") => terrain_check::run(&argv),
        Some("pruner-check") => pruner_check::run(&argv),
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

/// `World.Seed` from a procedural map's file name, `proceduralmap.<size>.<seed>.<protocol>.map`.
fn map_seed(path: &str) -> Option<u32> {
    let name = std::path::Path::new(path).file_name()?.to_str()?;
    let parts: Vec<&str> = name.split('.').collect();
    match parts.as_slice() {
        ["proceduralmap", _, seed, _, "map"] => seed.parse().ok(),
        _ => None,
    }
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
    // Item world models (`--entity-suffixes .worldmodel.prefab`: rsf-physx's dropped bodies).
    if let Some(suffixes) = flag(argv, "--entity-suffixes") {
        let suffixes: Vec<String> = suffixes.split(',').map(str::to_lowercase).collect();
        ids.extend(paths.iter().filter_map(|(id, p)| suffixes.iter().any(|x| p.to_lowercase().ends_with(x)).then_some(*id)));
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
    let input = BakeInput {
        build,
        bundles,
        paths,
        ids,
        gib_sources,
        door_poses: flag(argv, "--door-poses").map(|p| std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))).transpose()?,
        bones: flag(argv, "--bones").map(|p| std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))).transpose()?,
        target_poses: flag(argv, "--target-poses").map(|p| std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"))).transpose()?,
    };
    let (library, r) = bake(&input).map_err(|e| e.to_string())?;
    println!("baked in      {:.1} s", started.elapsed().as_secs_f64());
    println!(
        "prefab ids    {} wanted, {} without a path, {} not found in bundles",
        r.wanted, r.unnamed, r.not_found
    );
    println!(
        "prefabs       {} with colliders, {} without",
        r.with_colliders, r.without_colliders
    );
    println!(
        "parts         box {} sphere {} capsule {} mesh {}",
        r.parts[0], r.parts[1], r.parts[2], r.parts[3]
    );
    println!(
        "meshes        {} ({} triangles), {} undecodable",
        r.meshes, r.triangles, r.broken_meshes
    );
    println!("staged        {} prefabs with destruction-stage colliders", r.staged);
    println!("ignores       {} terrain-ignore volumes (TerrainCollisionTrigger)", r.terrain_ignores);
    println!("prevent       {} Prevent_Building colliders (triggers too), {} naming a monument", r.prevent_building, r.prevent_named);
    println!(
        "skipped       {} inactive objects, {} disabled, {} triggers, {} null meshes, {} realmed server colliders",
        r.skipped.inactive_objects,
        r.skipped.disabled,
        r.skipped.triggers,
        r.skipped.null_meshes,
        r.skipped.realmed
    );
    let layers: Vec<String> = r
        .layers
        .iter()
        .enumerate()
        .filter(|(_, n)| **n > 0)
        .map(|(l, n)| format!("{l}:{n}"))
        .collect();
    println!("layers        {}", layers.join(" "));
    println!("materials     {} distinct, {} references unresolved (default kept)", r.materials, r.unresolved_materials);
    println!("rerooted      {} parts under map-nested entities", r.rerooted);
    println!("doors         {} prefabs with door collider groups (.door sidecar)", r.doors);
    let (paired, unpaired) = r.door_pairs.iter().fold((0, 0), |(a, b), (_, p, u)| (a + p, b + u));
    println!(
        "door poses    {} of {} door prefabs move; parts {paired} paired by key, {unpaired} unpaired (--door-poses)",
        r.door_poses,
        r.door_pairs.len()
    );
    for (id, p, u) in &r.door_pairs {
        println!("  door        {p:3} paired {u:3} unpaired  {}", input.paths.get(id).map_or("?", String::as_str));
    }
    let (paired, unpaired) = r.bone_pairs.iter().fold((0, 0), |(a, b), (_, p, u)| (a + p, b + u));
    println!("bones         {} prefabs with bone parts; colliders {paired} paired by key, {unpaired} unpaired (--bones, .bone sidecar)", r.bones);
    for (id, _, u) in r.bone_pairs.iter().filter(|b| b.2 > 0) {
        println!("  bones       {u:3} unpaired  {}", input.paths.get(id).map_or("?", String::as_str));
    }
    let (paired, unpaired) = r.target_pairs.iter().fold((0, 0), |(a, b), (_, p, u)| (a + p, b + u));
    println!("targets       {} prefabs with target poses; parts {paired} paired by key, {unpaired} unpaired (--target-poses, .targ sidecar)", r.targets);
    println!("triggers      {} trigger colliders (.trig sidecar)", r.triggers);
    println!("destroyers    {} RandomDestroy/DestroyIfInMonumentNoBuildZone holding colliders", r.destroyers);
    for (id, g) in &r.gibs {
        println!("gib source    {id}: {g:?}");
    }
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
