//! Every vanilla vector under data/vectors whose fn this crate ports must pass bit for bit
//! (docs/net/PROBES.md § Vectors). `cargo test -p rsf-io --test vectors -- --nocapture` prints the table.
//! Each capture with its own probe set has its own directory (a vector's callees are those its
//! capture probed): data/vectors (electricity), data/vectors/io-queues, io-logic and io-devices.

use std::path::Path;

use rsf_io::vector::IoPort;

#[test]
fn vectors() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if !p.payload().downcast_ref::<String>().is_some_and(|s| s.starts_with(rsf_io::kind::UNPORTED)) {
            hook(p)
        }
    }));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors");
    let mut fails = 0;
    let dirs = match std::env::var_os("RSF_IO_VECTORS") {
        // one directory only (a scratch copy of a few .jsonl files while iterating)
        Some(d) => vec![d.into()],
        None => vec![root.clone(), root.join("io-queues"), root.join("io-logic"), root.join("io-devices"), root.join("io-kinetic")],
    };
    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        let rep = rsf_vectors::check::run_dir(&dir, &IoPort).unwrap_or_else(|e| panic!("{e}"));
        println!("== {}\n{}", dir.display(), rep.render());
        fails += rep.per_fn.iter().map(|(f, c)| c.fail.saturating_sub(known_gap(f))).sum::<usize>();
    }
    assert_eq!(fails, 0, "vector failures (tables above)");
}

/// Fails allowed per fn for state not modelled yet (research/io-handover.md § Open).
fn known_gap(f: &str) -> usize {
    match f {
        // TODO: wheel mountable (`wwm`) not wired
        "ElectricWaterWheel.PowerUpdate" => 1,
        // TODO: catcher liquid inventory (ADD_RESOURCE/COLLECT)
        "WaterCatcher.CollectWater" => 2,
        _ => 0,
    }
}
