//! shader-oracle: the client's original D3D11 shaders vs rsf-game's WGSL on identical inputs,
//! diffed per pixel. See README.md.
//!
//! shader-oracle selftest [--warp] [--out DIR]
//! shader-oracle layouts [--shader <name>] [--sample N]
//! shader-oracle run --material <name|section:pathid> [--variant KW,-KW] [--size N] [--warp] [--out DIR]
//! shader-oracle sweep --family <shader name> [--sample N] [--size N] [--warp] [--out DIR]
//! shader-oracle devices --material <name>          (reference on hardware vs WARP)
//! run/sweep: [--override proposal.wgsl] tests proposed WGSL against the reference.

#[cfg(not(windows))]
compile_error!("shader-oracle runs the client's D3D11 bytecode and needs Windows");

mod asm;
mod assets;
mod d3d;
mod diff;
mod gbuffer;
mod layouts;
mod material;
mod ours;
mod reference;
mod report;
mod run;
mod scene;
mod selftest;
mod sweep;
mod textures;
mod values;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let i = args.iter().position(|a| a == name)?;
    args.get(i + 1).map(String::as_str)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("shader-oracle: {e}");
            ExitCode::from(2)
        }
    }
}

/// File-system-safe form of a material or shader name.
pub fn slug(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .collect()
}

fn run() -> assets::Res<bool> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let warp = args.iter().any(|a| a == "--warp");
    let out = |default: PathBuf| flag(&args, "--out").map_or(default, PathBuf::from);
    if cmd == "selftest" {
        return selftest::run(warp, &out("out/oracle/selftest".into()));
    }
    let size = flag(&args, "--size").and_then(|s| s.parse().ok()).unwrap_or(256u32);
    let keywords: Vec<String> = flag(&args, "--variant")
        .map(|k| k.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect())
        .unwrap_or_default();
    let overrides = flag(&args, "--override")
        .map(|p| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}")))
        .transpose()?;
    let lib = assets::open()?;
    let res = rsf_assets::Resolver::new(&lib);
    match cmd {
        "layouts" => layouts::run(
            &res,
            flag(&args, "--shader"),
            flag(&args, "--sample").and_then(|s| s.parse().ok()).unwrap_or(0),
        ),
        "run" => {
            let name = flag(&args, "--material").ok_or("run needs --material")?;
            let opts = run::Options {
                size: (size, size),
                keywords,
                out: out(Path::new("out/oracle").join(slug(name))),
                overrides,
            };
            run::cli(&res, name, warp, &opts)
        }
        "devices" => {
            let name = flag(&args, "--material").ok_or("devices needs --material")?;
            let opts = run::Options {
                size: (size, size),
                keywords,
                out: out("out/oracle/devices".into()),
                overrides,
            };
            run::devices(&res, name, &opts)
        }
        "sweep" => {
            let family = flag(&args, "--family").ok_or("sweep needs --family")?;
            let sample = flag(&args, "--sample").and_then(|s| s.parse().ok()).unwrap_or(10);
            let dir = out(Path::new("out/oracle/sweep").join(slug(family)));
            let opts = run::Options {
                size: (size, size),
                keywords,
                out: dir,
                overrides,
            };
            sweep::run(&res, family, sample, warp, &opts)
        }
        _ => Err("usage: shader-oracle selftest|layouts|run|sweep (see README.md)".into()),
    }
}
