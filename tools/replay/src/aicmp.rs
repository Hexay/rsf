//! `replay aicmp <run-dir> [--within M]`: ours' live brains (`aitrace.jsonl`, `+rsf.ai.trace`)
//! against vanilla's animals in the same window: the pinned poses (`pins.json` `animals`, what a
//! viewer saw) and, when the capture has them, vanilla's FSM state entries (`clock_ticks`
//! `gen2_state`, tools/tap HerdTap). Per animal: path lengths, the first time ours strays more
//! than M m (default 2) from vanilla's last pinned pose, how many of vanilla's state entries ours
//! makes within 0.5 s, roam destinations apart, and both FSMs' state runs. docs/server/AI.md § Trace.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::ExitCode;

use serde_json::Value;

struct Pose {
    t: f64,
    pos: [f64; 3],
    state: String,
    dest: Option<[f64; 3]>,
}

fn v3(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

fn bits3(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    let f = |i: usize| a.get(i).and_then(Value::as_u64).map(|b| f64::from(f32::from_bits(b as u32)));
    Some([f(0)?, f(1)?, f(2)?])
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn path_len(p: &[Pose], until: f64) -> f64 {
    p.windows(2).filter(|w| w[1].t <= until).map(|w| dist(w[0].pos, w[1].pos)).sum()
}

/// The latest pose at or before `t`.
fn at(p: &[Pose], t: f64) -> Option<&Pose> {
    p.iter().take_while(|s| s.t <= t).last()
}

/// State entries (a pose whose state differs from the one before).
fn entries(p: &[Pose]) -> Vec<&Pose> {
    let mut out: Vec<&Pose> = Vec::new();
    for s in p {
        if !s.state.is_empty() && out.last().is_none_or(|l| l.state != s.state) {
            out.push(s);
        }
    }
    out
}

fn runs(p: &[Pose], n: usize) -> String {
    entries(p).iter().take(n).map(|s| format!("{:.1}:{}", s.t, s.state)).collect::<Vec<_>>().join(" ")
}

/// Ours' trace per uid; records before the pins' clock (`pre`) count as t = -1.
fn ours(dir: &Path) -> Result<BTreeMap<u64, Vec<Pose>>, String> {
    let path = dir.join("aitrace.jsonl");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out: BTreeMap<u64, Vec<Pose>> = BTreeMap::new();
    for l in text.lines() {
        let r: Value = serde_json::from_str(l).map_err(|e| format!("{}: {e}", path.display()))?;
        let (Some(uid), Some(pos)) = (r["uid"].as_u64(), v3(&r["pos"])) else { continue };
        let t = if r["pre"].as_bool() == Some(true) { -1.0 } else { r["t"].as_f64().unwrap_or(0.0) };
        let state = r["state"].as_str().unwrap_or("").to_string();
        out.entry(uid).or_default().push(Pose { t, pos, state, dest: v3(&r["dest"]) });
    }
    Ok(out)
}

type PerUid = BTreeMap<u64, Vec<Pose>>;

/// Vanilla's pinned tracks and FSM state entries per uid.
fn vanilla(pins: &Value) -> (PerUid, PerUid) {
    let mut tracks = BTreeMap::new();
    for p in pins["animals"]["pins"].as_array().into_iter().flatten() {
        let Some(uid) = p["uid"].as_u64() else { continue };
        let track = p["track"].as_array().into_iter().flatten();
        let poses = track.filter_map(|s| Some(Pose { t: s["t"].as_f64()?, pos: v3(&s["pos"])?, state: String::new(), dest: None }));
        tracks.insert(uid, poses.collect());
    }
    let mut states = BTreeMap::new();
    for (ent, ticks) in pins["clock_ticks"]["gen2_state"].as_object().into_iter().flatten() {
        let Ok(uid) = ent.parse::<u64>() else { continue };
        let list = ticks.as_array().into_iter().flatten().filter_map(|s| {
            Some(Pose { t: s["t"].as_f64()?, pos: bits3(&s["pos"])?, state: s["state"].as_str()?.to_string(), dest: bits3(&s["target"]) })
        });
        states.insert(uid, list.collect());
    }
    (tracks, states)
}

/// Vanilla's in-window state entries ours makes within 0.5 s, of how many, and each matched
/// roam's destinations apart.
fn match_states(o: &[Pose], v: &[Pose]) -> (usize, usize, Vec<f64>) {
    let ours = entries(o);
    let (mut hit, mut n, mut dests) = (0, 0, Vec::new());
    for e in entries(v).into_iter().filter(|e| e.t >= 0.0) {
        n += 1;
        let Some(m) = ours.iter().find(|m| m.state == e.state && (m.t - e.t).abs() <= 0.5) else { continue };
        hit += 1;
        if let (Some(a), Some(b)) = (m.dest, e.dest) {
            dests.push(dist(a, b));
        }
    }
    (hit, n, dests)
}

pub fn main(args: &[String]) -> ExitCode {
    let Some(dir) = args.first().map(Path::new) else {
        eprintln!("usage: replay aicmp <run-dir> [--within M]");
        return ExitCode::from(2);
    };
    let within = args.iter().position(|a| a == "--within").and_then(|i| args.get(i + 1)?.parse().ok()).unwrap_or(2.0);
    let res = std::fs::read_to_string(dir.join("pins.json")).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
    let (pins, ours) = match (res, ours(dir)) {
        (Ok(p), Ok(o)) => (p, o),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("aicmp: {e}");
            return ExitCode::FAILURE;
        }
    };
    let (tracks, states) = vanilla(&pins);
    let uids: BTreeSet<u64> = tracks.keys().chain(states.keys()).copied().filter(|u| ours.contains_key(u)).collect();
    let (mut strayed, mut hits, mut entries_n, mut dests) = (0, 0, 0, Vec::new());
    for uid in &uids {
        let o = &ours[uid];
        let track = tracks.get(uid).map_or(&[][..], Vec::as_slice);
        let stray = o.iter().filter(|r| track.first().is_some_and(|f| r.t >= f.t)).find_map(|r| {
            let v = at(track, r.t)?;
            (dist(v.pos, r.pos) > within).then(|| format!("{:.1}s {} {:.1}m", r.t, r.state, dist(v.pos, r.pos)))
        });
        strayed += usize::from(stray.is_some());
        let v = states.get(uid).map_or(&[][..], Vec::as_slice);
        let (hit, n, d) = match_states(o, v);
        (hits, entries_n) = (hits + hit, entries_n + n);
        let until = track.last().map_or(0.0, |l| l.t);
        let dd: Vec<String> = d.iter().map(|x| format!("{x:.2}")).collect();
        dests.extend(d);
        println!(
            "{uid}: pinned path vanilla {:.1}m ours {:.1}m, strays {}; states {hit}/{n} ±0.5 s, roam dest Δ [{}]\n  ours    {}\n  vanilla {}",
            path_len(track, until),
            path_len(o, until),
            stray.as_deref().unwrap_or("never"),
            dd.join(" "),
            runs(o, 10),
            if v.is_empty() { "(no gen2_state records)".to_string() } else { runs(v, 10) },
        );
    }
    let exact = dests.iter().filter(|&&d| d < 0.01).count();
    println!(
        "aicmp: {} animals, {strayed} strayed > {within} m; {hits}/{entries_n} vanilla state entries matched ±0.5 s; {exact}/{} matched roams' destinations < 1 cm",
        uids.len(),
        dests.len()
    );
    ExitCode::SUCCESS
}
