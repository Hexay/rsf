//! Every vanilla vector under data/vectors whose fn this crate ports must pass bit for bit
//! (docs/net/PROBES.md § Vectors). `cargo test -p rsf-io --test vectors -- --nocapture` prints the table.
//! Each capture with its own probe set has its own directory (a vector's callees are those its
//! capture probed): data/vectors (electricity) and data/vectors/io-queues.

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
    for dir in [root.clone(), root.join("io-queues")] {
        if !dir.is_dir() {
            continue;
        }
        let rep = rsf_vectors::check::run_dir(&dir, &IoPort).unwrap_or_else(|e| panic!("{e}"));
        println!("== {}\n{}", dir.display(), rep.render());
        fails += rep.totals().1;
    }
    assert_eq!(fails, 0, "vector failures (tables above)");
}
