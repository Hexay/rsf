//! `replay joins <run dir> [--tap F] [--span S] [--names F] [--ids]`: each player join, vanilla's (the
//! entry's `tap.jsonl`, the run dir's parent) beside ours' (`ours.jsonl`), paired by userid and
//! occurrence: the FinishLoading sends (one per EnterGame) and the update frames after the Ready,
//! relative to each side's Ready, each frame with its Entities / GroupEnter / GroupLeave counts and
//! its phase on the pins' clock (ms mod 125). Ours' pins' clock starts at server.log's `vanilla
//! clock` line; vanilla's is estimated from the join-update pin (`enter_games_by_user`) less the
//! raw Ready→first-send gap. Gotcha: vanilla's stamps are raw wall time, the pins' phases warped
//! (Time.time lag): a lag step during the join shows as vanilla's raw phases ≠ the pinned phase
//! while ours' equal it. docs/net/replay/STREAMS.md § Joins.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use capdiff::names::Names;
use capdiff::session::{self, Select, Session};
use rsf_net::{Direction, Packet};
use serde_json::Value;

use crate::plan::rpc_name;
use crate::regress::{flag, parse_flags};

/// Sends this close together are one frame's.
const FRAME: f64 = 0.004;
/// Vanilla's per-player update period.
const PERIOD: f64 = 0.125;
const CLOCK_LINE: &str = "rsf_server::clocks::vanilla: vanilla clock:";

#[derive(Default)]
struct Frame {
    t: f64,
    ents: usize,
    enter: usize,
    leave: usize,
    finish: bool,
}

struct Join {
    userid: u64,
    ready: f64,
    first_out: Option<f64>,
    finishes: Vec<f64>,
    frames: Vec<Frame>,
    /// Each entity its Entities sent, first send order.
    ents: Vec<Sent>,
}

struct Sent {
    id: u64,
    prefab: u32,
    /// After the Ready.
    t: f64,
    group: u32,
    parent: u64,
}

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("joins: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (pos, flags) = parse_flags(args, &["ids"])?;
    let pos = crate::regress::rundir::resolve_all(pos)?;
    let [dir] = pos.as_slice() else {
        return Err("usage: replay joins <run dir> [--tap F] [--span S] [--names F] [--ids]".into());
    };
    let ids = flag(&flags, "ids").is_some();
    let dir = Path::new(dir);
    let tap = flag(&flags, "tap").map_or_else(|| dir.parent().unwrap_or(dir).join("tap.jsonl"), PathBuf::from);
    let span: f64 = flag(&flags, "span").map_or(Ok(0.6), str::parse).map_err(|e| format!("--span: {e}"))?;
    let default_names = format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH);
    let names = Names::load(flag(&flags, "names").unwrap_or(&default_names)).unwrap_or_default();
    let van = joins(&tap, &names, span)?;
    let ours = joins(&dir.join("ours.jsonl"), &names, span)?;
    let clock = ours_clock_start(&dir.join("server.log"));
    let pins: Value = std::fs::read_to_string(dir.join("pins.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    println!("joins: vanilla {} / ours {} (times after each side's Ready; [ph] = pins' clock ms mod 125)", tap.display(), dir.display());
    if clock.is_none() {
        println!("  no `vanilla clock` line in server.log: ours' phases left out");
    }
    let mut seen: Vec<u64> = Vec::new();
    for v in &van {
        let k = seen.iter().filter(|&&u| u == v.userid).count();
        seen.push(v.userid);
        let o = ours.iter().filter(|o| o.userid == v.userid).nth(k);
        let o_ready = o.zip(clock).map(|(o, c)| o.ready - c);
        let v_ready = vanilla_ready(&pins, v, o_ready);
        println!("user {} join {}:", v.userid, k + 1);
        print_side("vanilla", v, v_ready);
        match o {
            Some(o) => print_side("ours", o, o_ready),
            None => println!("  ours     no matching session"),
        }
        if let Some(o) = o.filter(|_| ids) {
            print_ids(v, o, &names);
        }
        if let Some(ph) = o_ready.or(v_ready).and_then(|t| pinned_phase(&pins, v.userid, t)) {
            println!("  pinned phase [{:.0}]", ph * 1000.0);
        }
    }
    Ok(())
}

fn joins(path: &Path, names: &Names, span: f64) -> Result<Vec<Join>, String> {
    let recs = session::load(&path.display().to_string())?;
    let n = session::player_sessions(&recs).len();
    let mut out = Vec::new();
    for i in 0..n {
        if let Some(j) = join_of(&session::select(&recs, Select::Index(i), names)?, names, span) {
            out.push(j);
        }
    }
    Ok(out)
}

fn join_of(s: &Session, names: &Names, span: f64) -> Option<Join> {
    let ready = s.packets.iter().find(|p| p.dir == Direction::ClientToServer && p.ty == "Ready")?.t;
    // session times count from its start; `Join` keeps the capture's clock
    let mut j = Join { userid: s.userid, ready: s.start + ready, first_out: None, finishes: Vec::new(), frames: Vec::new(), ents: Vec::new() };
    let mut last = f64::NEG_INFINITY;
    for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t >= ready && p.t <= ready + span) {
        j.first_out.get_or_insert(s.start + p.t);
        let finish = rpc_name(p, names).as_deref() == Some("finishloading");
        if finish {
            j.finishes.push(p.t - ready);
        }
        let counted = matches!(p.ty.as_str(), "Entities" | "GroupEnter" | "GroupLeave");
        if !counted && !finish {
            continue;
        }
        if j.frames.is_empty() || p.t - last > FRAME {
            j.frames.push(Frame { t: p.t - ready, ..Frame::default() });
        }
        last = p.t;
        if let Some(Packet::Entities(e)) = p.packet()
            && let Some(n) = &e.entity.base_networkable
            && !j.ents.iter().any(|x| x.id == n.uid.0)
        {
            let parent = e.entity.parent.as_ref().map_or(0, |p| p.uid.0);
            j.ents.push(Sent { id: n.uid.0, prefab: n.prefab_id, t: p.t - ready, group: n.group, parent });
        }
        let f = j.frames.last_mut()?;
        match p.ty.as_str() {
            "Entities" => f.ents += 1,
            "GroupEnter" => f.enter += 1,
            "GroupLeave" => f.leave += 1,
            _ => {}
        }
        f.finish |= finish;
    }
    Some(j)
}

fn print_side(side: &str, j: &Join, ready_pt: Option<f64>) {
    let at = ready_pt.map_or_else(|| "?".to_string(), |t| format!("{t:.4}"));
    let fin: Vec<String> = j.finishes.iter().map(|t| format!("{t:+.3}")).collect();
    println!("  {side:<8} Ready at pt {at}, FinishLoading {}", fin.join(" "));
    let cells: Vec<String> = j.frames.iter().map(|f| cell(f, ready_pt)).collect();
    println!("           {}", cells.join("  "));
}

fn cell(f: &Frame, ready_pt: Option<f64>) -> String {
    let mut s = format!("{:+.3}", f.t);
    if let Some(r) = ready_pt {
        s += &format!("[{:.0}]", (r + f.t).rem_euclid(PERIOD) * 1000.0);
    }
    for (n, tag) in [(f.ents, "e"), (f.enter, "g+"), (f.leave, "g-")] {
        if n > 0 {
            s += &format!(" {tag}{n}");
        }
    }
    if f.finish {
        s += " FL";
    }
    s
}

/// `--ids`: the entities only one side sent within the span, by prefab, a few each as
/// `id+t gGROUP[layer:x,z] ^parent` (a window's fresh entities carry other ids in ours; saved ones
/// keep vanilla's).
fn print_ids(v: &Join, o: &Join, names: &Names) {
    let grid = rsf_server::entity::visibility::VisibilityGrid::vanilla();
    for (side, a, b) in [("vanilla", v, o), ("ours", o, v)] {
        let mut by: std::collections::BTreeMap<String, Vec<&Sent>> = std::collections::BTreeMap::new();
        let only: Vec<&Sent> = a.ents.iter().filter(|x| !b.ents.iter().any(|y| y.id == x.id)).collect();
        for &s in &only {
            let name = names.get(s.prefab);
            let short = name.rsplit('/').next().unwrap_or(&name).trim_end_matches(".prefab").to_owned();
            by.entry(short).or_default().push(s);
        }
        println!("  {side}-only e{}:", only.len());
        for (n, ents) in &by {
            let shown: Vec<String> = ents.iter().take(6).map(|s| sent_cell(s, &grid)).collect();
            println!("    {n}×{} {}", ents.len(), shown.join(" "));
        }
    }
}

fn sent_cell(s: &Sent, grid: &rsf_server::entity::visibility::VisibilityGrid) -> String {
    let g = if grid.is_special(s.group) {
        format!("g{}", s.group)
    } else {
        let (x, z, l) = grid.deconstruct(s.group);
        format!("g{}[{l}:{x},{z}]", s.group)
    };
    let parent = if s.parent == 0 { String::new() } else { format!(" ^{}", s.parent) };
    format!("{}{:+.3} {g}{parent}", s.id, s.t)
}

/// Ours' pins' clock origin, ours' seconds: the clock module logs at the window's opening.
fn ours_clock_start(log: &Path) -> Option<f64> {
    let text = std::fs::read_to_string(log).ok()?;
    let line = text.lines().find(|l| l.contains(CLOCK_LINE))?;
    line.split_whitespace().next()?.parse().ok()
}

/// Vanilla's Ready on the pins' clock: the user's join-update pin (master: a start; v5-style:
/// `[start, next]`) nearest `near`, less the raw Ready→first-send gap.
fn vanilla_ready(pins: &Value, j: &Join, near: Option<f64>) -> Option<f64> {
    let gap = j.first_out? - j.ready;
    let starts = pins.get("enter_games_by_user")?.get(j.userid.to_string())?.as_array()?;
    let est: Vec<f64> = starts.iter().filter_map(|v| v.as_f64().or_else(|| v.get(0)?.as_f64())).map(|s| s - gap).collect();
    match near {
        Some(n) => est.into_iter().min_by(|a, b| (a - n).abs().total_cmp(&(b - n).abs())),
        None => est.first().copied(),
    }
}

/// The pinned update phase (`update_phases_by_user`) of the segment holding pins' time `t`.
fn pinned_phase(pins: &Value, userid: u64, t: f64) -> Option<f64> {
    let segs = pins.get("update_phases_by_user")?.get(userid.to_string())?.as_array()?;
    let seg = |v: &Value| Some((v.get(0)?.as_f64()?, v.get(1)?.as_f64()?));
    let all: Vec<(f64, f64)> = segs.iter().filter_map(seg).collect();
    all.iter().rev().find(|s| s.0 <= t).or(all.first()).map(|s| s.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_pins_clock_helpers() {
        let pins = serde_json::json!({
            "update_phases_by_user": { "7": [[0.5, 0.105], [40.5, 0.029]] },
            "enter_games_by_user": { "7": [0.52, [12.0, 12.1]] },
        });
        assert_eq!(pinned_phase(&pins, 7, 0.1), Some(0.105));
        assert_eq!(pinned_phase(&pins, 7, 41.0), Some(0.029));
        let j = Join { userid: 7, ready: 100.0, first_out: Some(100.07), finishes: Vec::new(), frames: Vec::new(), ents: Vec::new() };
        let r = vanilla_ready(&pins, &j, Some(11.9));
        assert!(r.is_some_and(|r| (r - 11.93).abs() < 1e-9), "{r:?}");
        let f = Frame { t: 0.083, ents: 605, enter: 525, leave: 177, finish: true };
        assert_eq!(cell(&f, Some(2.716)), "+0.083[49] e605 g+525 g-177 FL");
    }
}
