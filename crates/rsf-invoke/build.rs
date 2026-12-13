//! `$OUT_DIR/<crate>.rs`: that crate's invokers (tools/invokers).

use std::path::Path;

fn main() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().map_err(|e| e.to_string())?;
    let out = std::env::var("OUT_DIR").map_err(|e| e.to_string())?;
    for g in invokers::generate(&root)? {
        println!("cargo::rerun-if-changed={}", root.join("crates").join(g.krate).join("src").display());
        std::fs::write(Path::new(&out).join(format!("{}.rs", g.krate)), g.source).map_err(|e| e.to_string())?;
    }
    for c in ["rsf-physics", "rsf-unity"] {
        println!("cargo::rerun-if-changed={}", root.join("crates").join(c).join("src").display());
    }
    Ok(())
}
