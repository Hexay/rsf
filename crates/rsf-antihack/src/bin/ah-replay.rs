//! ah-replay — replay oracle traces through rsf-antihack and compare with vanilla's verdicts.
//!
//!   ah-replay <trace.jsonl[.gz]>… [--resync] [--verbose] [--map M] [--colliders C]
//!   ah-replay pack --server ahtap.jsonl --client client.jsonl --out trace.jsonl.gz
//!   ah-replay convars <trace>      (live convars vs Config::default())

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use rsf_antihack::Config;
use rsf_antihack::oracle::replay::{Options, config_for, replay};
use rsf_antihack::oracle::trace::{Event, load, pack, save_gz};
use rsf_antihack::oracle::{default_world_paths, load_world};

fn flag(argv: &[String], name: &str) -> Option<String> {
    argv.iter()
        .position(|s| s == name)
        .and_then(|i| argv.get(i + 1))
        .cloned()
}

fn run_pack(argv: &[String]) -> Result<(), String> {
    let need = |n: &str| flag(argv, n).ok_or(format!("{n} is required"));
    let server = load(Path::new(&need("--server")?))?;
    let client = load(Path::new(&need("--client")?))?;
    let events = pack(server, client)?;
    let out = PathBuf::from(need("--out")?);
    save_gz(&out, &events)?;
    let fins = events.iter().filter(|e| matches!(e, Event::Fin(_))).count();
    println!(
        "{}: {} events, {fins} finalizes",
        out.display(),
        events.len()
    );
    Ok(())
}

fn run_convars(argv: &[String]) -> Result<(), String> {
    let path = argv.get(1).ok_or("convars <trace>")?;
    let (cfg, notes) = config_for(&load(Path::new(path))?);
    for n in notes {
        println!("{n}");
    }
    let diff = cfg.diff(&Config::default());
    if diff.is_empty() {
        println!("live convars match Config::default()");
    }
    for d in diff {
        println!("live vs default  {d}");
    }
    Ok(())
}

/// `probe <x> <z>`: terrain height and normal there, for chasing a speed/terrain mismatch.
fn run_probe(argv: &[String]) -> Result<(), String> {
    let num = |i: usize| -> Result<f32, String> {
        argv.get(i)
            .and_then(|s| s.parse().ok())
            .ok_or("probe <x> <z>".into())
    };
    let (x, z) = (num(1)?, num(2)?);
    let (map, lib) = default_world_paths();
    let world = load_world(&map, &lib)?;
    let n = world.terrain_normal(x, z);
    println!(
        "height {} normal ({}, {}, {})",
        world.terrain_height(x, z),
        n.x,
        n.y,
        n.z
    );
    Ok(())
}

fn run_replay(argv: &[String]) -> Result<(), String> {
    let (dmap, dlib) = default_world_paths();
    let map = flag(argv, "--map").map_or(dmap, PathBuf::from);
    let lib = flag(argv, "--colliders").map_or(dlib, PathBuf::from);
    let world = load_world(&map, &lib)?;
    let opts = Options {
        resync: argv.iter().any(|a| a == "--resync"),
    };
    let verbose = argv.iter().any(|a| a == "--verbose");
    let mut skip = false;
    for a in argv {
        if std::mem::take(&mut skip) {
            continue;
        }
        if a == "--map" || a == "--colliders" {
            skip = true;
            continue;
        }
        if a.starts_with("--") {
            continue;
        }
        let events = load(Path::new(a))?;
        let (cfg, notes) = config_for(&events);
        let report = replay(&events, &world, cfg, opts);
        println!("{a}: {}", report.summary());
        for n in notes {
            println!("  note {n}");
        }
        let verdicts: Vec<String> = report
            .verdicts
            .iter()
            .map(|(k, n)| format!("{k} {n}"))
            .collect();
        println!("  vanilla verdicts: {}", verdicts.join(", "));
        for (c, n) in report.by_category() {
            println!("  {n:6}  {c}");
        }
        for (l, n) in report.by_label() {
            println!("  label {l:10} {n}");
        }
        println!(
            "  drift: in-air {}, speed distance {}, violation level {}",
            report.drift_air, report.drift_speed, report.drift_level
        );
        if verbose {
            for m in &report.mismatches {
                println!(
                    "  {:?} f{} seq{} [{}] {}: ours {} | vanilla {}",
                    m.stage, m.frame, m.seq, m.label, m.category, m.ours, m.theirs
                );
            }
            for d in &report.drift_examples {
                println!("  drift {d}");
            }
            for (f, k) in &report.kicks_vanilla {
                println!("  vanilla kick f{f}: {k}");
            }
            for (f, k) in &report.kicks_ours {
                println!("  our kick f{f}: {k}");
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let result = match argv.first().map(String::as_str) {
        Some("pack") => run_pack(&argv),
        Some("convars") => run_convars(&argv),
        Some("probe") => run_probe(&argv),
        Some(_) => run_replay(&argv),
        None => Err(
            "usage: ah-replay <trace>… | pack … | convars <trace> (see src/bin/ah-replay.rs)"
                .into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
