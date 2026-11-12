//! Every vanilla vector under data/vectors whose fn this crate ports must pass bit for bit
//! (docs/net/PROBES.md § Vectors). `cargo test -p rsf-vehicle --test vectors -- --nocapture` prints
//! the table; `RSF_VECTORS_DIR` points it at a fresh capture instead. Engine parts: truth
//! `items.json` (out/truth/26139947, `task truth`; without it the EngineStorage vectors skip).

use std::path::{Path, PathBuf};

use rsf_vehicle::vector::{UNRECORDED, VehiclePort, load_engine_items};

#[test]
fn vectors() {
    let items = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947/items.json");
    let engine_items = load_engine_items(&items).unwrap_or_else(|e| {
        println!("engine parts: {e}");
        Default::default()
    });
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if !p.payload().downcast_ref::<String>().is_some_and(|s| s.starts_with(UNRECORDED)) {
            hook(p)
        }
    }));
    let dir = std::env::var_os("RSF_VECTORS_DIR").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors"));
    let rep = match rsf_vectors::check::run_dir(&dir, &VehiclePort { engine_items }) {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    println!("{}", rep.render());
    let (_, fail, _) = rep.totals();
    assert_eq!(fail, 0, "vector failures (table above)");
}
