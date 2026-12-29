//! `replay outside <run dir>… [--entries D] [--json F] [--names F] [--lines N]`: the `outside` section of runs already
//! made, from their report.json, idmap.json and both captures. `--entries D`: where vanilla's tap.jsonl and window.sav
//! are (`D/<run dir's name>`) when not in the run dir's parent. `--json F`: one line per run, `{run, outside, connections}`.
//! `--lines N`: differences listed per connection.
//! Gotcha: an action's target is mapped through idmap.json here, through the connection's own `Remap` in a replay.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use capdiff::names::Names;
use capdiff::session::{self, Select, Session, Shared};
use serde_json::{Value, json};

use super::gather::{Half, Raw, gather};
use super::{Command, Found, LINES, Member, judge_listing, report};
use crate::align::WINDOW;
use crate::paired::{Pairs, read_json};
use crate::regress::{flag, parse_flags};
use crate::sendcounts::default_names;
use crate::upstream::Span;

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("outside: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (dirs, flags) = parse_flags(args, &[])?;
    if dirs.is_empty() {
        return Err("usage: replay outside <run dir>… [--entries D] [--json F] [--names F] [--lines N]".into());
    }
    let lines = flag(&flags, "lines").map(|n| n.parse().map_err(|e| format!("--lines {n}: {e}"))).transpose()?.unwrap_or(LINES);
    let loaded = flag(&flags, "names").map(Names::load).transpose()?;
    let names = loaded.as_ref().unwrap_or_else(|| default_names());
    let mut out = flag(&flags, "json").map(|p| std::fs::File::create(p).map_err(|e| format!("{p}: {e}"))).transpose()?;
    for d in dirs.iter().map(Path::new) {
        let beside = d.parent().filter(|p| p.join("tap.jsonl").exists()).map(Path::to_owned);
        let given = || flag(&flags, "entries").zip(d.file_name()).map(|(e, name)| Path::new(e).join(name));
        let entry = beside.or_else(given).ok_or_else(|| format!("{}: no tap.jsonl beside it (--entries D)", d.display()))?;
        let (conns, found) = match of_run(d, &entry, names, lines) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("{}: skipped: {e}", d.display());
                continue;
            }
        };
        let total = report::total(&found);
        println!("{}{}", d.display(), report::total_text(&total));
        if let Some(f) = &mut out {
            let conns: Vec<Value> = conns.iter().zip(&found).map(|(c, f)| json!({ "conn": c, "outside": f })).collect();
            writeln!(f, "{}", json!({ "run": d, "outside": total, "connections": conns })).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The run's paired connections (vanilla's guids) and their results.
fn of_run(dir: &Path, entry: &Path, names: &Names, lines: usize) -> Result<(Vec<u64>, Vec<Found>), String> {
    let rep = read_json(&dir.join("report.json"))?;
    let tap = entry.join("tap.jsonl");
    let warp = crate::warp::Warp::of_capture(&tap)?;
    let load = |p: PathBuf| session::load(&p.display().to_string());
    let mut van = load(tap)?;
    van.iter_mut().for_each(|r| r.t = warp.at(r.t));
    let decoded = session::decode_all(&van);
    let ours = load(dir.join("ours.jsonl"))?;
    let pairs = Pairs::load(&dir.join("idmap.json"), &entry.join("window.sav"))?;
    let mut raws = Vec::new();
    for c in rep["connections"].as_array().ok_or("report.json has no connections")? {
        let (Some(v), Some(o)) = (c["conn"].as_u64(), c["ours_conn"].as_u64()) else { continue };
        let vs = session::select_shared(&van, &decoded, Select::Conn(v), names, Shared::All)?;
        let Ok(os) = session::select(&ours, Select::Conn(o), names) else {
            eprintln!("{}: conn {v} never in game on ours: left out", dir.display());
            continue;
        };
        // As align::life_report starts ours' life.
        let start = match rep["window"]["ours_origin"].as_f64().filter(|_| c["preconnected"] == true) {
            Some(t) => t - os.start,
            None => os.packets.iter().find(|p| p.label == "out RPCMessage finishloading(own)").map(|p| p.t).ok_or("ours has no FinishLoading")?,
        };
        let r = &c["report"];
        raws.push((v, raw_of(r, (&vs, &os), start, &pairs, names).ok_or("report.json: a connection without its window or actions")?, r));
    }
    let members: Vec<Member> = raws.iter().map(|(conn, raw, r)| Member { conn: *conn, raw, commands: commands(r) }).collect();
    Ok((raws.iter().map(|r| r.0).collect(), judge_listing(&members, &pairs, lines)))
}

fn actions(r: &Value) -> &[Value] {
    r["actions"].as_array().map_or(&[], Vec::as_slice)
}

fn commands(r: &Value) -> Vec<Command<'_>> {
    actions(r).iter().filter_map(command).collect()
}

/// `None` for a packet that is no RPC.
fn command(a: &Value) -> Option<Command<'_>> {
    let label = a["label"].as_str().filter(|l| l.starts_with("rpc "))?;
    Some(Command { n: a["n"].as_u64()? as usize, label, target: a["target"].as_u64(), t: [a["vanilla_t"].as_f64()?, a["ours_t"].as_f64()?] })
}

/// The windows align.rs cut, from the actions' times.
fn raw_of(r: &Value, (van, ours): (&Session, &Session), start: f64, pairs: &Pairs, names: &Names) -> Option<Raw> {
    let (from, to) = (r["window"][0].as_f64()?, r["window"][1].as_f64()?);
    let events = [crate::events::collect(van, names), crate::events::collect(ours, names)];
    let spans = |key: &str, start: f64, id: &dyn Fn(u64) -> u64| -> Option<Vec<Span>> {
        let t: Vec<f64> = actions(r).iter().map(|a| a[key].as_f64()).collect::<Option<_>>()?;
        let next = |n: usize| t.get(n + 1).copied().unwrap_or(f64::INFINITY);
        let span = |(n, a): (usize, &Value)| Span { from: t[n] + start, to: next(n).min(t[n] + WINDOW) + start, target: a["target"].as_u64().map(id) };
        Some(actions(r).iter().enumerate().map(span).collect())
    };
    let halves = [
        Half { session: van, events: &events[0], spans: spans("vanilla_t", from, &|v| v)?, start: from, end: to },
        Half { session: ours, events: &events[1], spans: spans("ours_t", start, &|v| pairs.ours(v).unwrap_or(v))?, start, end: start + (to - from) },
    ];
    Some(gather(halves, names))
}
