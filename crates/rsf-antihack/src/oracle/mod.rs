//! The vanilla oracle: trace format, offline replay, mismatch report. See docs/antihack/ANTIHACK.md.

pub mod replay;
pub mod report;
pub mod trace;

use std::path::{Path, PathBuf};

use rsf_physics::PhysicsWorld;
use rsf_physics::library::ColliderLibrary;

/// The repo's `out/` (gitignored), for the map and the baked colliders.
pub fn out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out")
}

/// `RSF_MAP` / `RSF_COLLIDERS`, else map 1000/12345 and the 25675327 bake under `out/`.
pub fn default_world_paths() -> (PathBuf, PathBuf) {
    let map = std::env::var_os("RSF_MAP")
        .map(PathBuf::from)
        .unwrap_or_else(|| out_dir().join("maps/proceduralmap.1000.12345.289.map"));
    let lib = std::env::var_os("RSF_COLLIDERS")
        .map(PathBuf::from)
        .unwrap_or_else(|| out_dir().join("physics/25675327/colliders.bin"));
    (map, lib)
}

pub fn load_world(map: &Path, colliders: &Path) -> Result<PhysicsWorld, String> {
    let bytes = std::fs::read(map).map_err(|e| format!("{}: {e}", map.display()))?;
    let map = rustmap_format::parse(&bytes).map_err(|e| format!("{}: {e}", map.display()))?;
    let lib =
        ColliderLibrary::load(colliders).map_err(|e| format!("{}: {e}", colliders.display()))?;
    PhysicsWorld::from_map(&map, &lib).map(|(w, _)| w)
}

/// An A/B rule toggle: `HYP_<name>` set (to anything) selects the candidate branch. Wrap a
/// candidate rule as `if hyp("X") { new } else { current }`, compare with tools/antihack/hyp.sh,
/// then promote or delete it — toggles are temporary (acacia docs/testing.md).
pub fn hyp(name: &str) -> bool {
    std::env::var_os(format!("HYP_{name}")).is_some()
}
