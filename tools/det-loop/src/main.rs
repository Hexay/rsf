//! `det-loop`: divergence finding on det scenarios, unattended (docs/net/replay/DET-LOOP.md).
//!
//! ```text
//! det-loop pass [name…] [--reruns 4] [--stepdiffs 1] [--build 26139947] [--dirty]
//!     # in a checkout at a master sha whose binaries are archived (tools/replay-at.sh <sha>)
//! det-loop board [sha]          # that master's board (default HEAD) and its totals
//! ```
//! Run from the checkout root. Writes out/det/board/<sha>.tsv, out/det/queue.tsv and
//! out/det/loop/<sha>/<scenario>/; vanilla re-runs go to out/det/probe/<recording>/<scenario>/.

mod board;
mod cmd;
mod diagnose;
mod entries;
mod layout;
mod locate;
mod pass;
mod queue;
mod rerun;
#[cfg(test)]
mod tests;

use std::process::ExitCode;

const USAGE: &str = "usage: det-loop pass [name…] [--reruns N] [--stepdiffs N] [--build B] [--dirty] | board [sha]";

fn num(v: Option<&String>, k: &str) -> Result<usize, String> {
    v.ok_or(format!("--{k} needs a value"))?.parse().map_err(|e| format!("--{k}: {e}"))
}

fn pass(args: &[String]) -> Result<(), String> {
    let mut o = pass::Opts { only: Vec::new(), reruns: 4, stepdiffs: 1, build: "26139947".into(), dirty: false };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--reruns" => o.reruns = num(it.next(), "reruns")?,
            "--stepdiffs" => o.stepdiffs = num(it.next(), "stepdiffs")?,
            "--build" => o.build = it.next().ok_or("--build needs a value")?.clone(),
            "--dirty" => o.dirty = true,
            f if f.starts_with("--") => return Err(format!("unknown flag {f}; {USAGE}")),
            name => o.only.push(name.to_owned()),
        }
    }
    pass::run(&o)
}

fn show_board(args: &[String]) -> Result<(), String> {
    let sha = match args.first() {
        Some(s) => s.clone(),
        None => cmd::read("git", &["rev-parse", "HEAD"])?,
    };
    let p = layout::board(&sha);
    let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e} (det-loop pass first)", p.display()))?;
    print!("{text}");
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        Some("pass") => pass(&args[1..]),
        Some("board") => show_board(&args[1..]),
        _ => Err(USAGE.into()),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("det-loop: {e}");
            ExitCode::from(2)
        }
    }
}
