//! `rsf-physics toggles --install <dir> --library <colliders.bin> --components <truth components.json> --out <f.togl>`:
//! the `.togl` sidecar for an existing library, which it doesn't touch (`library::toggled_parts`).

use std::path::PathBuf;

use rsf_physics::library::{ToggleInput, bake_toggles};

use crate::{builtin_meshes, load_library, prefab_bundles, required};

pub fn run(argv: &[String]) -> Result<(), String> {
    let install = PathBuf::from(required(argv, "--install")?);
    let library = load_library(&required(argv, "--library")?)?;
    let components = required(argv, "--components")?;
    let components = std::fs::read_to_string(&components).map_err(|e| format!("{components}: {e}"))?;
    let out = required(argv, "--out")?;
    let input = ToggleInput { library: &library, bundles: &prefab_bundles(&install)?, builtin_meshes: &builtin_meshes(&install)?, components: &components };
    let (toggled, lines) = bake_toggles(&input).map_err(|e| e.to_string())?;
    lines.iter().for_each(|l| println!("{l}"));
    std::fs::write(&out, toggled.encode(&library.build)).map_err(|e| format!("{out}: {e}"))?;
    println!("wrote         {out}: {} prefabs, {} meshes (build {})", toggled.nodes.len(), toggled.meshes.len(), library.build);
    Ok(())
}
