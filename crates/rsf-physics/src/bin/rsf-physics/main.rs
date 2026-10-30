//! rsf-physics — bake a prefab collider library from a game install, and load-test a world.
//!
//!   rsf-physics bake --install <dir> --map <f.map> --stringpool <stringpool.json> --out <colliders.bin>
//!                    [--cache <dir>] [--build <id>] [--entity-prefixes <path prefix,…>]
//!                    [--entities <truth entities.json> [--skip-prefixes <path prefix,…>]]
//!   rsf-physics bench --map <f.map> --library <colliders.bin> [--rays N] [--seed S]
//!   rsf-physics sample --map <f.map> --library <colliders.bin> --out <probes.bin> [--rays N]
//!   rsf-physics compare --map <f.map> --library <colliders.bin> --probes <probes.bin> --answers <answers.bin>
//!   rsf-physics list --library <colliders.bin> --stringpool <stringpool.json> [--prefix <path>]
//!   rsf-physics probe --map <f.map> --library <colliders.bin> --from x,y,z --dir x,y,z [--len L] [--mask M]
//!   rsf-physics tree --install <dir> --names <prefab name,…> [--cache <dir>]   (hierarchy dump)

mod bench;
mod list;
mod oracle;
mod probe;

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
        Some("compare") => oracle::compare(&argv),
        Some("list") => list::run(&argv),
        Some("probe") => probe::run(&argv),
        Some("tree") => run_tree(&argv),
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

pub(crate) fn load_map(path: &str) -> Result<rustmap_format::Map, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    rustmap_format::parse(&bytes).map_err(|e| format!("{path}: {e}"))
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

fn run_tree(argv: &[String]) -> Result<(), String> {
    let install = PathBuf::from(required(argv, "--install")?);
    let cache_dir = PathBuf::from(flag(argv, "--cache").unwrap_or_else(|| "out/physics/cache".into()));
    let names: Vec<String> = required(argv, "--names")?.split(',').map(str::to_owned).collect();
    let text = rsf_physics::library::dump_trees(&prefab_bundles(&install)?, &cache_dir, &names)
        .map_err(|e| e.to_string())?;
    print!("{text}");
    Ok(())
}

fn run_bake(argv: &[String]) -> Result<(), String> {
    let install = PathBuf::from(required(argv, "--install")?);
    let map = load_map(&required(argv, "--map")?)?;
    let pool = required(argv, "--stringpool")?;
    let out = PathBuf::from(required(argv, "--out")?);
    let cache_dir =
        PathBuf::from(flag(argv, "--cache").unwrap_or_else(|| "out/physics/cache".into()));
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
    let mut ids: Vec<u32> = map.world.prefabs.iter().map(|p| p.id).collect();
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
    for b in &bundles {
        println!("bundle        {}", b.display());
    }
    let started = Instant::now();
    let input = BakeInput {
        build,
        bundles,
        cache_dir,
        paths,
        ids,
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
        "skipped       {} inactive objects, {} disabled, {} triggers, {} null meshes, {} realmed server colliders, {} server-cull colliders",
        r.skipped.inactive_objects,
        r.skipped.disabled,
        r.skipped.triggers,
        r.skipped.null_meshes,
        r.skipped.realmed,
        r.skipped.server_cull
    );
    let layers: Vec<String> = r
        .layers
        .iter()
        .enumerate()
        .filter(|(_, n)| **n > 0)
        .map(|(l, n)| format!("{l}:{n}"))
        .collect();
    println!("layers        {}", layers.join(" "));
    library
        .save(&out)
        .map_err(|e| format!("{}: {e}", out.display()))?;
    println!("wrote         {} (build {})", out.display(), library.build);
    Ok(())
}
