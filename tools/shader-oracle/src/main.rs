//! shader-oracle: the client's original D3D11 shaders vs rsf-game's WGSL on identical inputs,
//! diffed per pixel. See README.md.
//!
//! shader-oracle selftest [--warp] [--out DIR]
//! shader-oracle layouts [--shader <name>] [--sample N]
//! shader-oracle kernels [--shader <substr>] [--out DIR]   (ComputeShader kernels, annotated asm)
//! shader-oracle run --material <name|section:pathid> [--variant KW,-KW] [--size N] [--warp] [--out DIR]
//! shader-oracle sweep --family <shader name> [--sample N] [--size N] [--warp] [--out DIR]
//! shader-oracle xlate-sweep [--shader <name>] [--all] [--sample N] [--variant KW,-KW] [--out DIR]
//! shader-oracle xlate-mesh [--shader <name>] [--sample N] [--size N] [--out DIR]
//! shader-oracle xlate-forward [--shader <name>] [--sample N] [--out DIR]
//! shader-oracle pass-census [--out FILE]
//! shader-oracle devices --material <name>          (reference on hardware vs WARP)
//! run/sweep: [--override proposal.wgsl] tests proposed WGSL against the reference;
//! [--raw-color _A,_B] uploads those Color properties unlinearised on the reference side.
//! shader-oracle replay --draw <rdc-export>/draws/<eid> [--material <name>] [--shader <substr>]
//!                      [--ours-inputs <shot-dir>/passes/<scene>/inputs.json] [--warp] [--out DIR]
//! shader-oracle scan --export <rdc-export> [--consts] [--shader <substr>] [--field _A,_B] [--reg ps:cb0:299]
//! shader-oracle runtime --export <rdc-export>[,<rdc-export>...] [--out summary.md] [--json values.json]
//! shader-oracle gputap <raw dir>[,<raw dir>...] [--build B] [--out state.json|DIR]
//! shader-oracle oursinfo --drawlist <shot-dir>/passes/<scene>/drawlist.json [--out ours-info.json]
//! shader-oracle reference --passes <shot-dir>/passes/<scene> [--out DIR] [--near 0.2] [--far 1500]
//!                         [--sun-scale K] [--raw-color _BaseColor] [--warp]

#[cfg(not(windows))]
compile_error!("shader-oracle runs the client's D3D11 bytecode and needs Windows");

mod asm;
mod assets;
mod capture;
mod d3d;
mod diff;
mod gbuffer;
mod gputap;
mod layouts;
mod material;
mod ours;
mod pass_census;
mod reference;
mod refscene;
mod report;
mod run;
mod scene;
mod selftest;
mod sweep;
mod textures;
mod values;
mod xlate_forward;
mod xlate_gbuffer;
mod xlate_mesh;
mod xlate_post;

#[allow(dead_code)]
#[path = "../../../crates/rsf-game/src/convert.rs"]
mod convert;
#[allow(dead_code)]
#[path = "../../../crates/rsf-game/src/umath.rs"]
mod umath;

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
    if cmd == "replay" {
        let draw = PathBuf::from(flag(&args, "--draw").ok_or("replay needs --draw <dir>")?);
        let dir = out(draw.join("replay"));
        let a = capture::ReplayArgs {
            draw: &draw,
            material: flag(&args, "--material"),
            shader_filter: flag(&args, "--shader"),
            ours_inputs: flag(&args, "--ours-inputs").map(Path::new),
            warp,
            out: &dir,
        };
        return capture::cli(assets::open, &a);
    }
    if cmd == "reference" {
        let passes = PathBuf::from(flag(&args, "--passes").ok_or("reference needs --passes <dir>")?);
        values::set_raw_colors(
            flag(&args, "--raw-color")
                .map(|k| k.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect())
                .unwrap_or_default(),
        );
        let num = |name: &str, d: f32| flag(&args, name).and_then(|v| v.parse().ok()).unwrap_or(d);
        let dir = out(passes.join("reference"));
        return refscene::cli(&refscene::Args {
            passes: &passes,
            out: &dir,
            warp,
            near: num("--near", 0.2),
            far: num("--far", 1500.0),
            sun_scale: num("--sun-scale", 1.0),
            only: flag(&args, "--only"),
            splat_colors: match flag(&args, "--splat-colors") {
                Some("raw") => refscene::SplatColors::Raw,
                _ => refscene::SplatColors::Linear,
            },
            post_from_ours: flag(&args, "--post-input") == Some("ours"),
        });
    }
    if cmd == "scan" {
        let export = PathBuf::from(flag(&args, "--export").ok_or("scan needs --export <dir>")?);
        let list = |name: &str| -> Vec<String> {
            flag(&args, name).map_or(Vec::new(), |v| v.split(',').map(str::to_string).collect())
        };
        let regs = list("--reg")
            .iter()
            .map(|r| capture::scan::parse_reg(r))
            .collect::<assets::Res<Vec<_>>>()?;
        let filter = flag(&args, "--shader").unwrap_or("");
        let consts = args.iter().any(|a| a == "--consts");
        return capture::scan::run(assets::open, &export, filter, &list("--field"), &regs, consts);
    }
    if cmd == "oursinfo" {
        let dl = PathBuf::from(
            flag(&args, "--drawlist").ok_or("oursinfo needs --drawlist <.../drawlist.json>")?,
        );
        let default = dl.with_file_name(fidelity::oursinfo::FILE);
        return capture::oursinfo::run(&dl, flag(&args, "--out").map_or(default, PathBuf::from).as_path());
    }
    if cmd == "gputap" {
        let dirs: Vec<PathBuf> = args
            .get(1)
            .filter(|a| !a.starts_with("--"))
            .ok_or("gputap needs <raw dir>[,<raw dir>...]")?
            .split(',')
            .map(PathBuf::from)
            .collect();
        return gputap::cli(&dirs, flag(&args, "--build"), flag(&args, "--out").map(Path::new));
    }
    if cmd == "runtime" {
        let exports: Vec<PathBuf> = flag(&args, "--export")
            .ok_or("runtime needs --export <dir>[,<dir>...]")?
            .split(',')
            .map(PathBuf::from)
            .collect();
        return capture::runtime::cli(
            &exports,
            flag(&args, "--out").map(Path::new),
            flag(&args, "--json").map(Path::new),
        );
    }
    let size = flag(&args, "--size").and_then(|s| s.parse().ok()).unwrap_or(256u32);
    let keywords: Vec<String> = flag(&args, "--variant")
        .map(|k| k.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect())
        .unwrap_or_default();
    let overrides = flag(&args, "--override")
        .map(|p| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}")))
        .transpose()?;
    values::set_raw_colors(
        flag(&args, "--raw-color")
            .map(|k| k.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect())
            .unwrap_or_default(),
    );
    values::set_forced(flag(&args, "--set").unwrap_or(""))?;
    let lib = assets::open()?;
    let res = rsf_assets::Resolver::new(&lib);
    match cmd {
        "layouts" => layouts::run(
            &res,
            flag(&args, "--shader"),
            flag(&args, "--sample").and_then(|s| s.parse().ok()).unwrap_or(0),
        ),
        "xlate-post" => {
            let dim = |name: &str, d: u32| flag(&args, name).and_then(|v| v.parse().ok()).unwrap_or(d);
            xlate_post::cli(&res, (dim("--width", 640), dim("--height", 360)), warp, &out("out/post".into()))
        }
        "kernels" => refscene::clouds::kernel::cli(&res, flag(&args, "--shader"), flag(&args, "--out").map(Path::new)),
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
        "xlate-sweep" => {
            let dir = out("out/oracle/xlate-sweep".into());
            let sweep = xlate_gbuffer::Args {
                sample: flag(&args, "--sample").and_then(|s| s.parse().ok()).unwrap_or(10),
                shader: flag(&args, "--shader"),
                all: args.iter().any(|a| a == "--all"),
                size: (size, size),
                keywords: &keywords,
                out: &dir,
            };
            xlate_gbuffer::cli(&res, &sweep, warp)
        }
        "xlate-forward" => {
            let dir = out("out/oracle/xlate-forward".into());
            let forward = xlate_forward::Args {
                sample: flag(&args, "--sample").and_then(|s| s.parse().ok()).unwrap_or(4),
                shader: flag(&args, "--shader"),
                size: (size, size),
                out: &dir,
            };
            xlate_forward::cli(&res, &forward, warp)
        }
        "pass-census" => pass_census::cli(&res, &out("out/oracle/pass-census.md".into()), flag(&args, "--runs").map(Path::new)),
        "xlate-mesh" => {
            let dir = out("out/oracle/xlate-mesh".into());
            let mesh = xlate_mesh::Args {
                sample: flag(&args, "--sample").and_then(|s| s.parse().ok()).unwrap_or(2),
                shader: flag(&args, "--shader"),
                skinned: args.iter().any(|a| a == "--skinned"),
                images: args.iter().any(|a| a == "--images"),
                size: (size, size),
                out: &dir,
            };
            xlate_mesh::cli(&res, &mesh, warp)
        }
        "sweep" => {
            let family =flag(&args, "--family").ok_or("sweep needs --family")?;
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
