//! `vectors <probe.jsonl|run dir> [--out data/vectors] [--cap 24] [--per-shape 2] [--around] [--map SIZE,SEED[,LEVEL]]`
//! (also `replay vectors`). `--map`: for records without a `map` key (captures before 2026-12-13). `--around`: see
//! [`crate::around`].

use std::path::PathBuf;
use std::process::ExitCode;

use crate::extract::{Options, extract};
use crate::format::MapId;

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("vectors: {e}");
            ExitCode::from(2)
        }
    }
}

fn map_id(s: &str) -> Option<MapId> {
    let mut p = s.splitn(3, ',');
    let (size, seed) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    Some(MapId { size, seed, level: p.next().unwrap_or("Procedural Map").to_owned() })
}

fn run(args: &[String]) -> Result<(), String> {
    let mut input = None;
    let mut out = PathBuf::from("data/vectors");
    let mut opt = Options { cap: 24, per_shape: 2, map: None, around: false };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--out" => out = PathBuf::from(val()?),
            "--cap" => opt.cap = val()?.parse().map_err(|_| "--cap: a count")?,
            "--per-shape" => opt.per_shape = val()?.parse().map_err(|_| "--per-shape: a count")?,
            "--around" => opt.around = true,
            "--map" => opt.map = Some(map_id(val()?).ok_or("--map: SIZE,SEED[,LEVEL]")?),
            _ if input.is_none() => input = Some(PathBuf::from(a)),
            _ => return Err(format!("unexpected {a}")),
        }
    }
    let mut input = input.ok_or("usage: vectors <probe.jsonl|run dir> [--out dir] [--cap N] [--per-shape N]")?;
    if input.is_dir() {
        input = input.join("probe.jsonl");
    }
    let sum = extract(&input, &out, &opt)?;
    for (f, (seen, kept)) in &sum.per_fn {
        println!("{f}: {seen} calls, kept {kept}");
    }
    println!("vectors: {} records -> {} vectors in {} files under {}", sum.records, sum.vectors, sum.per_fn.len(), out.display());
    Ok(())
}
