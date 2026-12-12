//! `replay spawndiff <vanilla det-spawns.jsonl | det run dir> <ours det-spawns.jsonl | dir>
//! [--offset N] [--frames N] [--pos-tol M] [--names stringpool.json] [--json F]`: aligns the two
//! net-id streams (tools/tap SpawnLog, `rsf_server::determinism::spawnlog`) and names the first
//! missing, extra or out-of-order take, where ours' ids start to drift from vanilla's, the save
//! records only one side loaded, the kills that differ, and paired spawns whose parent or position
//! differ (`lineage`). Ours' frame = vanilla's + `--offset` (default 1). Exit 0
//! when the streams agree. See docs/net/replay/STREAMS.md § Spawn stream.

mod align;
pub mod first;
mod lineage;
mod report;
pub mod scope;
mod stream;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::regress::{flag, parse_flags};

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("spawndiff: {e}");
            ExitCode::from(2)
        }
    }
}

fn file(p: &str) -> PathBuf {
    let dir = Path::new(p).join("det-spawns.jsonl");
    if dir.exists() { dir } else { PathBuf::from(p) }
}

fn run(args: &[String]) -> Result<bool, String> {
    let (pos, flags) = parse_flags(args, &[])?;
    let [a, b] = pos.as_slice() else {
        return Err("usage: replay spawndiff <vanilla det-spawns.jsonl|dir> <ours det-spawns.jsonl|dir> [--offset N] [--frames N] [--pos-tol M] [--names F] [--json F]".into());
    };
    let num = |k, d| flag(&flags, k).map_or(Ok(d), str::parse).map_err(|e| format!("--{k}: {e}"));
    let frames = num("frames", i64::MAX)?;
    let vanilla = stream::load(&file(a), 0, frames)?;
    let ours = stream::load(&file(b), num("offset", 1)?, frames)?;
    let default_names = format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH);
    let pool = capdiff::names::Names::load(flag(&flags, "names").unwrap_or(&default_names)).unwrap_or_default();
    let tol = flag(&flags, "pos-tol").map_or(Ok(0.01), str::parse).map_err(|e| format!("--pos-tol: {e}"))?;
    let (text, json, clean) = report::render(&vanilla, &ours, &pool, tol);
    print!("{text}");
    if let Some(p) = flag(&flags, "json") {
        crate::write(Path::new(p), &serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?)?;
    }
    Ok(clean)
}
