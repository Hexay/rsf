//! `uiprefab export <scenarios.jsonl> [--count <n>] [--only <prefab path>]`: UI prefabs of the player's install
//! as uioracle scenarios (`Prefab.Layout`, plus `FlexElementBase.PerformLayout` for a prefab with Flexbox
//! components). `--count` (default 60, 0 = every prefab that fits) sizes the deterministic sample
//! (`rsf_uiload::sample`); `--only` exports one prefab. The file holds install data: keep it under out/.

use std::io::Write;
use std::process::ExitCode;

use rsf_uiload::install::{ui_roots, with_install};
use rsf_uiload::read::Loader;
use rsf_uiload::{Port, Prefab, sample, scenario};

fn value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn export(out: &str, count: usize, only: Option<&str>) -> std::io::Result<Option<String>> {
    let mut file = std::io::BufWriter::new(std::fs::File::create(out)?);
    let wrote = with_install(|res, cat| -> std::io::Result<String> {
        let mut loader = Loader::new(res);
        let found = ui_roots(res, cat, &loader);
        let wanted = found.roots.iter().filter(|(path, _)| only.is_none_or(|o| o == path));
        let prefabs: Vec<Prefab> = wanted.filter_map(|(path, at)| loader.load(path, *at).ok()).collect();
        let picked = if only.is_some() { (0..prefabs.len()).collect() } else { sample::pick(&prefabs, count) };
        let (mut layouts, mut flexes, mut transitions, mut graphics, mut gradients) = (0, 0, 0, 0, 0);
        let has = |prefab: &Prefab, classes: &[&str]| prefab.nodes.iter().flat_map(|n| n.slots()).any(|c| classes.contains(&c.class.as_str()));
        for prefab in picked.iter().map(|&i| &prefabs[i]) {
            if prefab.has(Port::Ui) {
                writeln!(file, "{}", scenario::layout(prefab))?;
                layouts += 1;
                // TODO: UIGradient.ModifyMesh is not ported; a prefab with one has no graphics scenario.
                if has(prefab, &["UIGradient"]) {
                    gradients += 1;
                } else if has(prefab, &["Image", "RawImage"]) {
                    writeln!(file, "{}", scenario::graphics(prefab))?;
                    graphics += 1;
                }
            }
            if prefab.has(Port::Flex) {
                writeln!(file, "{}", scenario::flex(prefab))?;
                flexes += 1;
            }
            if prefab.has(Port::Flex) && prefab.has(Port::Transition) {
                writeln!(file, "{}", scenario::transition(prefab))?;
                transitions += 1;
            }
        }
        file.flush()?;
        Ok(format!("{} of {} UI prefabs: {layouts} Prefab.Layout + {graphics} Prefab.Graphics ({gradients} left out for a UIGradient) + {flexes} Flexbox + {transitions} FlexTransition scenarios", picked.len(), prefabs.len()))
    })?;
    wrote.transpose()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some("export"), Some(out)) = (args.first().map(String::as_str), args.get(1)) else {
        eprintln!("usage: uiprefab export <scenarios.jsonl> [--count <n>] [--only <prefab path>]");
        return ExitCode::from(2);
    };
    let count = value(&args, "--count").and_then(|c| c.parse().ok()).unwrap_or(60);
    match export(out, count, value(&args, "--only").as_deref()) {
        Ok(Some(summary)) => {
            eprintln!("uiprefab: {summary} -> {out}");
            ExitCode::SUCCESS
        }
        Ok(None) => {
            eprintln!("SKIPPED: client install absent (Steam app 252490)");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("uiprefab: {e}");
            ExitCode::FAILURE
        }
    }
}
