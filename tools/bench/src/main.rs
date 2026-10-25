//! `bench compare <a.json> <b.json>`: B relative to A. `bench summary <run.json> [top]`: one run.

use bench::compare::compare;
use bench::report::Report;
use bench::summary::summary;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: bench compare <a.json> <b.json> | bench summary <run.json> [top]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let run = || -> Result<String, String> {
        match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["compare", a, b] => Ok(compare(&Report::read(Path::new(a))?, &Report::read(Path::new(b))?)),
            ["summary", a] => Ok(summary(&Report::read(Path::new(a))?, 10)),
            ["summary", a, n] => {
                let top = n.parse().map_err(|_| format!("top: not a number: {n}"))?;
                Ok(summary(&Report::read(Path::new(a))?, top))
            }
            _ => Err(USAGE.into()),
        }
    };
    match run() {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("bench: {e}");
            ExitCode::FAILURE
        }
    }
}
