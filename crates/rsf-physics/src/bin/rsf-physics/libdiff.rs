//! `rsf-physics libdiff --library <a.bin> --other <b.bin> --stringpool <stringpool.json>
//! [--allow-prefix <path>]`: is `b` `a` plus additions? Prints each section's removed/changed/added
//! counts and every key outside `--allow-prefix`; fails on any removal, change or such addition.

use rsf_physics::library::{diff::diff, read_stringpool};

use crate::{flag, load_library, required};

pub fn run(argv: &[String]) -> Result<(), String> {
    let a = load_library(&required(argv, "--library")?)?;
    let b = load_library(&required(argv, "--other")?)?;
    let pool = required(argv, "--stringpool")?;
    let paths = read_stringpool(&std::fs::read_to_string(&pool).map_err(|e| format!("{pool}: {e}"))?)
        .map_err(|e| e.to_string())?;
    let name = |k: &u32| paths.get(k).map_or_else(|| format!("#{k}"), |p| p.to_lowercase());
    let allow = flag(argv, "--allow-prefix").unwrap_or_default().to_lowercase();
    let (sections, flags) = diff(&a, &b);
    let mut bad = 0;
    for (s, (removed, changed, added)) in &sections {
        let foreign: Vec<String> = added.iter().map(name).filter(|p| allow.is_empty() || !p.starts_with(&allow)).collect();
        println!("{s:20} removed {:4} changed {:4} added {:4} (outside prefix {})", removed.len(), changed.len(), added.len(), foreign.len());
        for k in removed.iter().chain(changed) {
            println!("  {s}: {} {}", if removed.contains(k) { "removed" } else { "changed" }, name(k));
        }
        for p in &foreign {
            println!("  {s}: added {p}");
        }
        bad += removed.len() + changed.len() + if allow.is_empty() { 0 } else { foreign.len() };
    }
    for (f, same) in &flags {
        println!("{f:20} {}", if *same { "identical" } else { "DIFFERENT" });
        bad += usize::from(!same);
    }
    for (which, l) in [("library", &a), ("other", &b)] {
        let (named, none) = l.surface_counts();
        println!("{which}: parts {:016x}, {named} colliders with a surface name, {none} without", l.parts_hash());
    }
    if bad > 0 {
        return Err(format!("{bad} differences beyond additions"));
    }
    println!("additive");
    Ok(())
}
