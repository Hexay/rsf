//! `rsf-physics list --library <colliders.bin> --stringpool <stringpool.json> [--prefix <path>]
//! [--detail]`: every pooled `.prefab` under the prefix with its baked part count (0 = absent
//! from the library); `--detail` prints each part's layer, excluded layers, shape and transform
//! chain.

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
    let ids: std::collections::HashMap<String, u32> = paths.iter().map(|(id, p)| (p.to_lowercase(), *id)).collect();
    for (p, n) in &rows {
        println!("{n:4}  {p}");
        if detail {
            for part in library.prefab(ids[p]).unwrap_or_default() {
                let bounds = match part.shape {
                    rsf_physics::library::PartShape::Mesh { mesh, .. } => library
                        .meshes()
                        .get(mesh as usize)
                        .map(|m| format!(" local bounds {:?} tris {}", m.local_bounds(), m.triangle_count())),
                    _ => None,
                };
                println!(
                    "        layer {:?} exclude {:#x} {:?}{} chain {:?}",
                    part.layer, part.exclude_layers, part.shape, bounds.unwrap_or_default(), part.chain
                );
            }
        }
    }
    println!("{} prefabs, {empty} without colliders", rows.len());
    Ok(())
}
