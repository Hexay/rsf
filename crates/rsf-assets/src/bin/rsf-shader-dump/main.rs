//! Offline D3D11 bytecode of the client's shaders (no game process involved): lists shaders,
//! outlines a Shader object, and extracts a pass's subprogram DXBC with its signatures, Unity's
//! constant-buffer layout (`params`) and `fxc /dumpbin` disassembly when the Windows SDK is
//! installed, under `out/` only.
//! docs/client/FIDELITY.md § Offline shader bytecode.
//!
//! rsf-shader-dump --list <substr>
//! rsf-shader-dump --structure <shader name> [--depth N]
//! rsf-shader-dump --extract <shader name> [--pass N] [--keywords A,B] [--out out/fidelity/dxbc]
//! rsf-shader-dump --compute <compute shader name> [--out out/fidelity/dxbc]

mod compute;
mod extract;
mod params;
mod tree;

use rsf_assets::{Library, Resolver, install, object, shader};
use std::error::Error;
use std::process::ExitCode;

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let i = args.iter().position(|a| a == name)?;
    args.get(i + 1).map(String::as_str)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rsf-shader-dump: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = install::client_bundles().ok_or("no Rust client install found")?;
    let lib = Library::open_dir(&dir)?;
    let res = Resolver::new(&lib);
    let list = flag(&args, "--list").map(str::to_ascii_lowercase);
    let target = flag(&args, "--structure").or(flag(&args, "--extract"));
    if let Some(name) = flag(&args, "--compute") {
        let out = std::path::Path::new(flag(&args, "--out").unwrap_or("out/fidelity/dxbc"));
        return compute::find_and_dump(&res, name, out);
    }
    if list.is_none() && target.is_none() {
        return Err("want --list, --structure or --extract".into());
    }
    for id in res.ids() {
        let Ok(s) = res.section(id) else { continue };
        for o in
            s.sf.objects
                .iter()
                .filter(|o| o.class_id == shader::CLASS_SHADER)
        {
            let Ok(meta) = shader::read(s, o) else {
                continue;
            };
            if let Some(needle) = &list {
                if meta.name.to_ascii_lowercase().contains(needle.as_str()) {
                    println!(
                        "{}\t{} passes",
                        meta.name,
                        meta.sub_shaders
                            .iter()
                            .map(|x| x.passes.len())
                            .sum::<usize>()
                    );
                }
                continue;
            }
            if Some(meta.name.as_str()) != target {
                continue;
            }
            let full = object::read(&s.data, &s.sf, o)?;
            if args.iter().any(|a| a == "--structure") {
                let depth = flag(&args, "--depth")
                    .and_then(|d| d.parse().ok())
                    .unwrap_or(6);
                let mut out = String::new();
                tree::outline(&full, 0, depth, &mut out);
                print!("{out}");
            } else {
                let filter = extract::Filter {
                    keywords: flag(&args, "--keywords")
                        .map(|k| k.split(',').map(str::to_string).collect())
                        .unwrap_or_default(),
                    pass: flag(&args, "--pass").and_then(|p| p.parse().ok()),
                };
                let out = std::path::Path::new(flag(&args, "--out").unwrap_or("out/fidelity/dxbc"));
                extract::extract(&meta, &full, &filter, out)?;
            }
            return Ok(());
        }
    }
    if let Some(t) = target {
        return Err(format!("no shader named {t:?} (try --list)").into());
    }
    Ok(())
}
