//! `calldiff <vanilla probe.jsonl> <ours trace.jsonl> [flags]` (lib.rs); exit 0 when no call
//! differs, 1 otherwise, 2 on bad input. `replay calldiff` adds entry and run-dir resolution.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut pos, mut flags) = (Vec::new(), Vec::new());
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.strip_prefix("--") {
            Some("all") => flags.push(("all".to_owned(), String::new())),
            Some(k) => flags.push((k.to_owned(), it.next().unwrap_or_default())),
            None => pos.push(a),
        }
    }
    let res = match (pos.as_slice(), calldiff::Opts::parse(&flags)) {
        ([v, o], Ok(opts)) => calldiff::run(Path::new(v), Path::new(o), &opts),
        (_, Err(e)) => Err(e),
        _ => Err(format!("usage: calldiff <vanilla probe.jsonl> <ours trace.jsonl> {}", calldiff::USAGE)),
    };
    match res {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("calldiff: {e}");
            ExitCode::from(2)
        }
    }
}
