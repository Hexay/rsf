//! Every vanilla vector under data/vectors whose fn this crate ports must pass bit for bit
//! (docs/net/PROBES.md § Vectors). `cargo test -p rsf-io --test vectors -- --nocapture` prints the table.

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
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors");
    let rep = match rsf_vectors::check::run_dir(&dir, &IoPort) {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    println!("{}", rep.render());
    let (_, fail, _) = rep.totals();
    assert_eq!(fail, 0, "vector failures (table above)");
}
