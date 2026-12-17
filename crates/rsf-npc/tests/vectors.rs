//! Every vanilla vector under data/vectors whose fn this crate ports must pass bit for bit
//! (docs/net/PROBES.md § Vectors). `cargo test -p rsf-npc --test vectors -- --nocapture` prints the
//! table; `RSF_NPC_VECTORS=<dir>` checks another capture.

use std::path::{Path, PathBuf};

use rsf_npc::vector::{NpcPort, UNRECORDED};

#[test]
fn vectors() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if !p.payload().downcast_ref::<String>().is_some_and(|s| s.starts_with(UNRECORDED)) {
            hook(p)
        }
    }));
    if rsf_vectors::board::leg(Ok(&NpcPort)) {
        return;
    }
    let dir = std::env::var("RSF_NPC_VECTORS")
        .or_else(|_| std::env::var("RSF_VECTORS_DIR"))
        .map_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors"), PathBuf::from);
    let rep = match rsf_vectors::check::run_dir(&dir, &NpcPort) {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    println!("{}", rep.render());
    rep.outcomes_to_env();
    if std::env::var_os("RSF_NPC_ALL").is_some() {
        print_all_fails(&dir);
    }
    let (_, fail, _) = rep.totals();
    assert_eq!(fail, 0, "vector failures (table above)");
}

/// `RSF_NPC_ALL=1`: every failing vector, not only each fn's first.
fn print_all_fails(dir: &Path) {
    let all: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| rsf_vectors::format::load(&e.path()).ok())
        .flatten()
        .collect();
    let mut probed: std::collections::HashSet<String> = all.iter().map(|v| v.f.clone()).collect();
    probed.extend(all.iter().flat_map(|v| v.calls.iter().map(|c| c.f.clone())));
    for v in &all {
        match rsf_vectors::check::check(&NpcPort, v, &probed) {
            rsf_vectors::Outcome::Fail(e) => println!("FAIL {}: {e}", v.src),
            rsf_vectors::Outcome::FailUnmodelled(e) => println!("FAIL-UNMODELLED {}: {e}", v.src),
            rsf_vectors::Outcome::Skip(e) if !e.starts_with("not ported") => println!("SKIP {} {}: {e}", v.f, v.src),
            _ => {}
        }
    }
}
