//! The engine-free ports' generated invokers (docs/net/PROBES.md § Vectors) against the vectors of
//! `RSF_VECTORS_DIR`: `cargo test -p rsf-invoke --test vectors -- --nocapture` prints the table.

use std::path::PathBuf;

use rsf_invoke::{InvokePort, invokers};
use rsf_vectors::reason;

#[test]
fn every_blocked_port_names_its_reason() {
    let odd: Vec<_> = invokers().filter_map(|i| Some((i.site, i.call.err()?))).filter(|(_, w)| reason::parse(w).is_none()).collect();
    assert!(odd.is_empty(), "{odd:#?}");
}

#[test]
fn vectors() {
    if rsf_vectors::board::leg(Ok(&InvokePort::default())) {
        return;
    }
    let Some(dir) = std::env::var_os("RSF_VECTORS_DIR").map(PathBuf::from) else { return };
    let rep = rsf_vectors::check::run_dir(&dir, &InvokePort::default()).unwrap_or_else(|e| panic!("{e}"));
    println!("== {}\n{}", dir.display(), rep.render());
    rep.outcomes_to_env();
    rep.status_to_env("RSF_VECTORS_STATUS", None);
    let fails: usize = rep.per_fn.values().map(|c| c.fail).sum();
    assert!(fails == 0 || std::env::var_os("RSF_EMIT_FAILS").is_some(), "{fails} vector failures (table above)");
}
