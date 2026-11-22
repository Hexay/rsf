//! `rsf-physics list --library <colliders.bin> --stringpool <stringpool.json> [--prefix <path>]
//! [--detail] [--triggers]`: every pooled `.prefab` under the prefix with its baked part count (0 =
//! absent from the library); `--detail` prints each part's layer, excluded layers, shape and
//! transform chain; `--triggers` counts (and with `--detail` prints) the `.trig` sidecar's parts too.

use rsf_physics::library::read_stringpool;

use crate::{flag, load_library, required};

pub fn run(argv: &[String]) -> Result<(), String> {
    let library = load_library(&required(argv, "--library")?)?;
    let pool = required(argv, "--stringpool")?;
    let paths = read_stringpool(&std::fs::read_to_string(&pool).map_err(|e| format!("{pool}: {e}"))?)
        .map_err(|e| e.to_string())?;
    let prefix = flag(argv, "--prefix").unwrap_or_default().to_lowercase();
    let mut rows: Vec<(String, usize)> = paths
        .iter()
        .filter_map(|(id, p)| {
            let p = p.to_lowercase();
            (p.ends_with(".prefab") && p.starts_with(&prefix))
                .then(|| (p, library.prefab(*id).map_or(0, <[_]>::len)))
        })
        .collect();
    rows.sort();
    let empty = rows.iter().filter(|r| r.1 == 0).count();
    let detail = argv.iter().any(|a| a == "--detail");
    let triggers = argv.iter().any(|a| a == "--triggers");
    let ids: std::collections::HashMap<String, u32> = paths.iter().map(|(id, p)| (p.to_lowercase(), *id)).collect();
    let print = |kind: &str, parts: &[rsf_physics::library::Part]| {
        for part in parts {
            println!("        {kind}layer {:?} exclude {:#x} {:?} chain {:?}", part.layer, part.exclude_layers, part.shape, part.chain);
        }
    };
    for (p, n) in &rows {
        let trig = if triggers { library.triggers(ids[p]) } else { &[] };
        if triggers {
            println!("{n:4} {:3}t  {p}", trig.len());
        } else {
            println!("{n:4}  {p}");
        }
        if detail {
            print("", library.prefab(ids[p]).unwrap_or_default());
            print("trigger ", trig);
        }
    }
    println!("{} prefabs, {empty} without colliders", rows.len());
    Ok(())
}
