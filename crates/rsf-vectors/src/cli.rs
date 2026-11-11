//! `vectors <probe.jsonl|run dir> [--out data/vectors] [--cap 24] [--per-shape 2]` (also `replay vectors`).

use std::path::PathBuf;
use std::process::ExitCode;

use crate::extract::{Options, extract};

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("vectors: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let mut input = None;
    let mut out = PathBuf::from("data/vectors");
    let mut opt = Options { cap: 24, per_shape: 2 };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--out" => out = PathBuf::from(val()?),
            "--cap" => opt.cap = val()?.parse().map_err(|_| "--cap: a count")?,
            "--per-shape" => opt.per_shape = val()?.parse().map_err(|_| "--per-shape: a count")?,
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
