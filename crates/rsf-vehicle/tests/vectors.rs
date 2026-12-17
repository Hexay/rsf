//! Every vanilla vector under data/vectors whose fn this crate ports must pass bit for bit
//! (docs/net/PROBES.md § Vectors). `cargo test -p rsf-vehicle --test vectors -- --nocapture` prints
//! the table; `RSF_VECTORS_DIR` points it at a fresh capture instead. Engine parts: truth
//! `items.json` (out/truth/26139947, `task truth`; without it the EngineStorage vectors skip);
//! shore distances: its `shore.1000.12345.bin` (the scenarios' world). `RSF_REGRESS_TRUTH`
//! names a staged truth dir instead.

use std::path::{Path, PathBuf};

use rsf_vehicle::shore::Shore;
use rsf_vehicle::vector::{UNRECORDED, VehiclePort, load_engine_items};

#[test]
fn vectors() {
    let truth = std::env::var_os("RSF_REGRESS_TRUTH").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947"));
    let engine_items = load_engine_items(&truth.join("items.json")).unwrap_or_else(|e| {
        println!("engine parts: {e}");
        Default::default()
    });
    let shore = Shore::load_world(&truth, 1000, 12345).inspect_err(|e| println!("shore map: {e}")).ok();
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if !p.payload().downcast_ref::<String>().is_some_and(|s| s.starts_with(UNRECORDED)) {
            hook(p)
        }
    }));
    let port = VehiclePort { engine_items, shore };
    if rsf_vectors::board::leg(Ok(&port)) {
        return;
    }
    let dir = std::env::var_os("RSF_VECTORS_DIR").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors"));
    let rep = match rsf_vectors::check::run_dir(&dir, &port) {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    println!("{}", rep.render());
    rep.outcomes_to_env();
    let (_, fail, _) = rep.totals();
    assert_eq!(fail, 0, "vector failures (table above)");
}
