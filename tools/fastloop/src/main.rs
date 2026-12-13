//! - `fastloop publicize <src dir> <dst dir> [--never-inline]`
//! - `fastloop modmap <src dir>`: `<file>\t<module path>` for every file of the crate
//! - `fastloop overlay <modmap> <old src> <new src> <out.rs> <changed file>…`: the overlay crate's root;
//!   exit 3 with a `FULL <file>: <why>` line per edit that needs the normal build.
//!   FASTLOOP_ALL=1 (tools/fastloop/compare.sh) counts every fn of those files as changed.

use std::path::Path;
use std::process::ExitCode;

use fastloop::{modmap, overlay, publicize};

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let copy = |src: &str, dst: &str, never| publicize::publicize(Path::new(src), Path::new(dst), never).map(|f| println!("publicized {} files", f.len()));
    let r = match a.as_slice() {
        ["publicize", src, dst] => copy(src, dst, false).map(|()| true),
        ["publicize", src, dst, "--never-inline"] => copy(src, dst, true).map(|()| true),
        ["modmap", src] => modmap::print(Path::new(src)).map(|()| true),
        ["overlay", map, old, new, out, files @ ..] => overlay::run(Path::new(map), Path::new(old), Path::new(new), Path::new(out), files),
        _ => Err("usage: fastloop publicize|modmap|overlay (see src/main.rs)".into()),
    };
    match r {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(3),
        Err(e) => {
            eprintln!("fastloop: {e}");
            ExitCode::from(2)
        }
    }
}
