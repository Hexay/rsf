//! `replay heartbeat <tap.jsonl>…`: one line per capture, the heartbeat phase and the inventory runs
//! its probe lines give.

use std::path::Path;
use std::process::ExitCode;

use capdiff::names::Names;
use capdiff::session::{self, Select};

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
    let resent = resent(tap, &warp, &clocks, wall0)?;
    Ok(format!("{}; messages: {resent}; inventory: {inventory}", super::phase(&lines, &clocks, 0.0, wall0)))
}

fn resent(tap: &str, warp: &warp::Warp, clocks: &[clock_ticks::Rec], wall0: Option<f64>) -> Result<super::Phase, String> {
    let names = Names::load(&format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH))?;
    let mut recs = session::load(tap)?;
    recs.iter_mut().for_each(|r| r.t = warp.at(r.t));
    let players = session::player_sessions(&recs);
    let sessions = players.iter().map(|p| session::select(&recs, Select::Conn(p.0), &names)).collect::<Result<Vec<_>, _>>()?;
    Ok(super::from_resends(sessions.iter(), &names, clocks, 0.0, wall0))
}
