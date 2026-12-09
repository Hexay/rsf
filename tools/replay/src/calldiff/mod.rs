//! `replay calldiff`: the first call where ours and vanilla part, frame by frame (tools/calldiff).
//!
//! ```text
//! replay calldiff gen --fns <glob,…> --out F [--reads] [--stack N]  # the probes file for both sides (arm.rs)
//! replay calldiff <vanilla probe.jsonl | dir> <ours trace.jsonl | dir> [calldiff flags]
//! replay calldiff <regress entry> [calldiff flags]  # out/regress/<e>/probe.jsonl vs this checkout's newest run
//! replay calldiff <repro run dir r<n>> [calldiff flags]  # its probe.jsonl vs replay/trace.jsonl
//! ```
//! Vanilla: `probe.jsonl` captured with the gen file (`repro up|run --probes F`); ours: the
//! replay's trace of it (`--probes F` arms `+rsf.trace F` too; `RSF_REGRESS_SERVER` for regress).
//! Exit 0 when no call differs, 1 otherwise, 2 on bad input. docs/net/REPLAY.md § Which tool.

mod arm;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::regress::{parse_flags, rundir};

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("calldiff: {e}");
            ExitCode::from(2)
        }
    }
}

fn file_in(p: &str, name: &str) -> PathBuf {
    let p = Path::new(p);
    if p.is_dir() { p.join(name) } else { p.to_path_buf() }
}

/// (vanilla probe.jsonl, ours trace.jsonl) from the positionals.
fn inputs(pos: &[String]) -> Result<(PathBuf, PathBuf), String> {
    match pos {
        [entry] if Path::new(entry).join("replay/trace.jsonl").is_file() => {
            let dir = Path::new(entry);
            Ok((dir.join("probe.jsonl"), dir.join("replay/trace.jsonl")))
        }
        [entry] => {
            let dir = if Path::new(entry).is_dir() { PathBuf::from(entry) } else { Path::new("out/regress").join(entry) };
            let run = rundir::newest_own(&dir)?;
            Ok((dir.join("probe.jsonl"), run.join("trace.jsonl")))
        }
        [v, o] => Ok((file_in(v, "probe.jsonl"), file_in(&rundir::resolve(o)?, "trace.jsonl"))),
        _ => Err(format!("usage: replay calldiff <vanilla probe.jsonl|dir> <ours trace.jsonl|dir> | <entry> {} | gen --fns …", calldiff::USAGE)),
    }
}

fn run(args: &[String]) -> Result<bool, String> {
    let (pos, flags) = parse_flags(args, &["all", "reads", "wide"])?;
    if pos.first().map(String::as_str) == Some("gen") {
        return arm::main(&flags).map(|()| true);
    }
    let (vp, op) = inputs(&pos)?;
    let opts = calldiff::Opts::parse(&flags)?;
    // a det entry or run (det.jsonl beside its probe.jsonl) pairs frames by index (docs/net/replay/DET.md)
    match calldiff::run_det(&vp, &op, &opts)? {
        Some(same) => Ok(same),
        None => calldiff::run(&vp, &op, &opts),
    }
}
