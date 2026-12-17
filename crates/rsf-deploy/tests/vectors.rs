//! Every vanilla vector under data/vectors whose fn this crate ports must pass bit for bit
//! (docs/net/PROBES.md § Vectors). `cargo test -p rsf-deploy --test vectors -- --nocapture` prints the table.

use std::path::Path;

use rsf_deploy::vector::{DeployPort, UNRECORDED};

#[test]
fn vectors() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if !p.payload().downcast_ref::<String>().is_some_and(|s| s.starts_with(UNRECORDED)) {
            hook(p)
        }
    }));
    if rsf_vectors::board::leg(Ok(&DeployPort)) {
        return;
    }
    // RSF_VECTORS_DIR: a private capture's vectors (docs/net/PASSIVE-CAPTURE.md)
    let dir = std::env::var_os("RSF_VECTORS_DIR").map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors"), Into::into);
    let rep = match rsf_vectors::check::run_dir(&dir, &DeployPort) {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    println!("{}", rep.render());
    rep.outcomes_to_env();
    let (_, fail, _) = rep.totals();
    assert_eq!(fail, 0, "vector failures (table above)");
}
