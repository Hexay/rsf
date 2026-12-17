//! Every vanilla vector under data/vectors whose fn this crate ports must pass bit for bit
//! (docs/net/PROBES.md § Vectors). Plant data: truth `plants.json` (out/truth/26139947, `task truth`).
//! `cargo test -p rsf-farm --test vectors -- --nocapture` prints the table.

use std::path::Path;
use std::sync::Arc;

use rsf_farm::props::Plants;
use rsf_farm::vector::{FarmPort, oracle};

#[test]
fn vectors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let plants = root.join("out/truth/26139947/plants.json");
    let components = std::fs::read_to_string(root.join("out/truth/26139947/components.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let plants = match (Plants::load(&plants), components) {
        (Ok(mut p), Some(c)) => {
            p.add_dispensers(&c);
            Arc::new(p)
        }
        (Err(e), _) => {
            println!("skipped: {e} (run `task truth` for build 26139947)");
            return;
        }
        (Ok(_), None) => panic!("truth components.json missing or unparsable"),
    };
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if !p.payload().downcast_ref::<String>().is_some_and(|s| s.starts_with(oracle::UNRECORDED)) {
            hook(p)
        }
    }));
    if rsf_vectors::board::leg(Ok(&FarmPort { plants: plants.clone() })) {
        return;
    }
    // RSF_VECTORS_DIR: a fresh capture's vectors before they are copied into data/vectors
    let dir = std::env::var_os("RSF_VECTORS_DIR").map_or_else(|| root.join("data/vectors"), Into::into);
    let rep = match rsf_vectors::check::run_dir(&dir, &FarmPort { plants }) {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    println!("{}", rep.render());
    rep.outcomes_to_env();
    let (_, fail, _) = rep.totals();
    assert_eq!(fail, 0, "vector failures (table above)");
}
