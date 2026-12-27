//! `replay heartbeat <tap.jsonl>…`: one line per capture, the heartbeat phase and the inventory runs
//! its probe lines give.

use std::path::Path;
use std::process::ExitCode;

use crate::{clock_ticks, probes, warp};

pub fn main(args: &[String]) -> ExitCode {
    let mut rc = ExitCode::SUCCESS;
    for a in args {
        match phase(a) {
            Ok(p) => println!("{a}: {p}"),
            Err(e) => {
                println!("{a}: error: {e}");
                rc = ExitCode::from(2);
            }
        }
    }
    rc
}

fn phase(tap: &str) -> Result<String, String> {
    let clocks = clock_ticks::load(tap)?;
    let wall0 = warp::wall_offsets(&clocks).first().map(|w| w[1]);
    let warp = warp::Warp::for_capture(&clocks, true);
    let path = Path::new(tap).with_file_name("probe.jsonl");
    let mut lines = if path.exists() { probes::load(&path)? } else { Vec::new() };
    let inventory = crate::inventory_runs::describe(&lines, &clocks);
    lines.iter_mut().for_each(|r| r.t = warp.at(r.t));
    Ok(format!("{}; inventory: {inventory}", super::phase(&lines, &clocks, 0.0, wall0)))
}
