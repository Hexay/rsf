//! `uicensus [--list | --scripts <dll> [n]]`: every UI prefab of the player's install through the loader; prints the
//! `## Prefab census` section of docs/client/UI-PORT.md (`--list`: the prefab names instead; `--scripts`: the top
//! `n` (40) unported classes of a DLL with their serialized fields, tab separated).

use std::process::ExitCode;

use rsf_uiload::census::Census;
use rsf_uiload::install::{ui_roots, with_install};
use rsf_uiload::read::Loader;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let list = args.iter().any(|a| a == "--list");
    let scripts = args.iter().position(|a| a == "--scripts").and_then(|i| Some((args.get(i + 1)?.clone(), args.get(i + 2).and_then(|n| n.parse().ok()).unwrap_or(40))));
    let ran = with_install(|res, cat| {
        let mut loader = Loader::new(res);
        let found = ui_roots(res, cat, &loader);
        let mut census = Census::default();
        for (name, at) in &found.roots {
            match loader.load(name, *at) {
                Ok(prefab) if list => println!("{name}\t{} nodes", prefab.own_nodes().len()),
                Ok(prefab) => census.add(&prefab),
                Err(e) => census.failed.push(format!("{name}: {e}")),
            }
        }
        if let Some((dll, top)) = &scripts {
            print!("{}", census.scripts(dll, *top));
        } else if !list {
            let sources: Vec<String> = found.sources.iter().map(|(what, n)| format!("{n} {what}")).collect();
            let how = format!("{} UI roots = every RectTransform of every bundle section whose parent is none or a plain Transform, plus catalog prefabs with a Canvas on a plain-Transform root; by source: {}", found.roots.len(), sources.join(", "));
            print!("{}", census.markdown(&how));
        }
        for fail in census.failed.iter().take(20) {
            eprintln!("failed: {fail}");
        }
    });
    match ran {
        Ok(Some(())) => ExitCode::SUCCESS,
        Ok(None) => {
            eprintln!("SKIPPED: client install absent (Steam app 252490)");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("uicensus: {e}");
            ExitCode::FAILURE
        }
    }
}
