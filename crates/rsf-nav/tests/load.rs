//! Loads vanilla's small-map navmesh through vanilla's library and runs each query once.
//! `RSF_NAVMESH` / `RSF_RUSTNATIVE` override the defaults; skipped when either is missing.

use std::path::PathBuf;

use rsf_nav::NavMesh;

fn path(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var).map_or_else(|| default.into(), Into::into)
}

#[test]
fn queries() {
    let lib = path("RSF_RUSTNATIVE", "/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so");
    let nav = path("RSF_NAVMESH", concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/nav/proceduralmap.1000.12345.289.navmesh"));
    if !lib.exists() || !nav.exists() {
        println!("skipped: no {} or {}", lib.display(), nav.display());
        return;
    }
    let m = match NavMesh::load(&lib, &nav, 4) {
        Ok(m) => m,
        Err(e) => panic!("{e}"),
    };
    let (a, poly) = m.sample_position([-50.0, 20.0, -40.0], [5.0, 100.0, 5.0], false, false).unwrap_or_default();
    assert!(poly != 0 && m.is_valid_poly(poly), "sample at the gather spot: {a:?}");
    let (b, _) = m.sample_position([-30.0, 20.0, -60.0], [5.0, 100.0, 5.0], false, false).unwrap_or_default();
    let mut r = 0;
    let p = m.calculate_path(&mut r, a, b, false);
    assert!(p.as_ref().is_some_and(|p| !p.corners.is_empty()), "{p:?}");
    let mut r = 0;
    let pts = m.donut_points(&mut r, a, 20.0, 10.0, 0.3, 8, false);
    let mut r = 0;
    let hit = m.raycast(&mut r, a, b, false);
    println!("sample {a:?} poly {poly}; path {:?}; donut {pts:?}; ray {hit:?}", p.map(|p| p.corners.len()));
}
