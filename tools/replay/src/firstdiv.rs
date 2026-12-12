//! `replay firstdiv <vanilla dir | ours A dir> <ours dir> [--offset N] [--pos-tol M] [--names F]`:
//! every frame-stamped stream both dirs hold, each stream's first divergence and the earliest
//! overall with a few records around it. Exit 0 when nothing differs. See docs/net/replay/STREAMS.md
//! § First divergence. `firstdiv out/regress/<e>` = against this checkout's newest run of it
//! (`<e>/mine`, `regress/rundir.rs`).
//!
//! Modes ([`Mode`]): a det run (vanilla's frame census; ours' frame = vanilla's + `--offset`, 1),
//! A/B (two of ours' runs; offset 0), or a replay window (vanilla's time-stamped `rand.jsonl` /
//! `watch.jsonl` against the replay's out dir; frames are ours').
//!
//! A stream is one [`STREAMS`] entry: it reads its files from both dirs and returns its first
//! divergences in the mode's frames, or a note why it was skipped.

use std::path::Path;
use std::process::ExitCode;

use capdiff::names::Names;

use crate::randdiff;
use crate::regress::{flag, parse_flags, rundir};
use crate::spawndiff::first::{First, firsts};
use crate::statediff::watch;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Det,
    Ab,
    Window,
}

pub struct Ctx<'a> {
    pub a: &'a Path,
    pub b: &'a Path,
    pub mode: Mode,
    pub offset: i64,
    pub tol: f32,
    /// `--wire-tol` seconds (0.05): a send moving more than this parts the wire stream.
    pub wire_tol: f64,
    pub pool: Names,
}

/// `Err` = skipped, with why.
type Found = Result<Vec<First>, String>;

type Stream = fn(&Ctx) -> Result<Found, String>;

const STREAMS: &[(&str, Stream)] = &[("spawns", spawns), ("draws", draws), ("watch", watch_stream), ("wire", crate::firstdiv_wire::stream)];

pub fn main(args: &[String]) -> ExitCode {
    match run(args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("firstdiv: {e}");
            ExitCode::from(2)
        }
    }
}

pub fn mode_of(a: &Path) -> Mode {
    let has = |f: &str| a.join(f).exists();
    match (has("det-rand.jsonl"), has("randlog.jsonl"), has("det-spawns.jsonl")) {
        (true, ..) => Mode::Det,
        (false, true, _) => Mode::Ab,
        (false, false, true) => Mode::Det,
        _ => Mode::Window,
    }
}

fn run(args: &[String]) -> Result<bool, String> {
    let (mut pos, flags) = parse_flags(args, &[])?;
    if let [store] = pos.as_slice() {
        pos.push(Path::new(store).join(rundir::MINE).display().to_string());
    }
    let pos = rundir::resolve_all(pos)?;
    let [a, b] = pos.as_slice() else {
        return Err("usage: replay firstdiv <vanilla dir | ours A dir> [<ours dir>, default <A>/mine] [--offset N] [--pos-tol M] [--wire-tol S] [--names F]".into());
    };
    let (a, b) = (Path::new(a), Path::new(b));
    let mode = mode_of(a);
    let offset = flag(&flags, "offset").map_or(Ok(if mode == Mode::Det { 1 } else { 0 }), str::parse).map_err(|e| format!("--offset: {e}"))?;
    let tol = flag(&flags, "pos-tol").map_or(Ok(0.01), str::parse).map_err(|e| format!("--pos-tol: {e}"))?;
    let wire_tol = flag(&flags, "wire-tol").map_or(Ok(0.05), str::parse).map_err(|e| format!("--wire-tol: {e}"))?;
    let default_names = format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH);
    let pool = Names::load(flag(&flags, "names").unwrap_or(&default_names)).unwrap_or_default();
    let ctx = Ctx { a, b, mode, offset, tol, wire_tol, pool };
    match mode {
        Mode::Window => println!("firstdiv: {} / {} (window: paired by time; frames are ours')", a.display(), b.display()),
        _ => println!("firstdiv: {} / {} (ours frame = {} + {offset})", a.display(), b.display(), if mode == Mode::Ab { "A's" } else { "vanilla's" }),
    }
    let mut found: Vec<First> = Vec::new();
    for (name, stream) in STREAMS {
        match stream(&ctx)? {
            Ok(f) => found.extend(f),
            Err(note) => println!("  skipped {name}: {note}"),
        }
    }
    found.sort_by_key(|f| f.frame);
    for f in &found {
        println!("  {:<9} f{:<6} {}", f.stream, f.frame, f.what);
    }
    // the boot's (f-1) divergences are listed, but the earliest is a frame's when there is one
    let Some(e) = found.iter().find(|f| f.frame >= 0).or(found.first()) else {
        println!("no divergence in the streams compared");
        return Ok(true);
    };
    println!("earliest: {} at frame {}", e.stream, e.frame);
    for c in &e.context {
        println!("  {c}");
    }
    Ok(false)
}

fn need(dir: &Path, f: &str) -> Result<(), String> {
    if dir.join(f).exists() { Ok(()) } else { Err(format!("no {f} in {}", dir.display())) }
}

/// det-spawns.jsonl: takes, parent, position, reparent, kills (`spawndiff`).
fn spawns(c: &Ctx) -> Result<Found, String> {
    let f = "det-spawns.jsonl";
    if let Err(note) = need(c.a, f).and(need(c.b, f)) {
        return Ok(Err(note));
    }
    if c.mode == Mode::Window {
        return Ok(Err("window: vanilla's det-spawns frames are its own Time.frameCount".into()));
    }
    Ok(Ok(firsts(&c.a.join(f), &c.b.join(f), c.offset, c.tol, &c.pool)?))
}

/// Draws: vanilla's det census or time-stamped rand.jsonl against ours' randlog, or ours A/B (`randdiff`).
fn draws(c: &Ctx) -> Result<Found, String> {
    let ours = c.b.join("randlog.jsonl");
    if let Err(note) = need(c.b, "randlog.jsonl") {
        return Ok(Err(note));
    }
    match c.mode {
        Mode::Ab => {
            let (la, lb) = (randdiff::load(&c.a.join("randlog.jsonl"))?, randdiff::load(&ours)?);
            let d = randdiff::ab::diff(&la, &lb);
            let Some(p) = d.first.as_ref() else { return Ok(Ok(Vec::new())) };
            let frame = p.a.as_ref().or(p.b.as_ref()).and_then(|r| r.frame).unwrap_or(0) as i64;
            let side = |r: &Option<randdiff::Rec>| r.as_ref().map_or("-".to_owned(), |r| randdiff::ab::rec_line(r, la.boot));
            let what = format!("{:?} at draw {}: A {} / B {}", p.kind, p.index, side(&p.a), side(&p.b));
            let context = d.render().0.lines().take(6).map(str::to_owned).collect();
            Ok(Ok(vec![First { stream: "draws", frame: frame - c.offset, what, context }]))
        }
        Mode::Window => window_draws(c, &ours),
        Mode::Det => {
            let census = c.a.join("det-rand.jsonl");
            let (text, json, _) = randdiff::det::diff(&census, &randdiff::load(&ours)?, c.offset, i64::MAX)?;
            let Some(frame) = json["first"]["frame"].as_i64() else { return Ok(Ok(Vec::new())) };
            let mut lines = text.lines().map(str::to_owned);
            let what = lines.next().unwrap_or_default();
            Ok(Ok(vec![First { stream: "draws", frame, what, context: lines.take(5).collect() }]))
        }
    }
}

/// A replay window: per recorded site, ours' pinned calls against vanilla's (`randdiff`'s
/// vanilla mode, the replay's `pins.json`); frame = ours' frame at the mismatch's time.
fn window_draws(c: &Ctx, ours: &Path) -> Result<Found, String> {
    if let Err(note) = need(c.a, "rand.jsonl") {
        return Ok(Err(note));
    }
    let (lv, lo) = (randdiff::load(&c.a.join("rand.jsonl"))?, randdiff::load(ours)?);
    let r = randdiff::vanilla::diff(&lv, &lo, &c.b.join("pins.json"), randdiff::vanilla::TOL)?;
    let frame_at = |t: f64| lo.recs[..lo.recs.partition_point(|x| x.t <= t)].last().and_then(|x| x.frame).unwrap_or(0) as i64;
    let line = |m: &randdiff::vanilla::Mismatch| {
        let f = m.ours.as_ref().and_then(|o| o.frame).map_or_else(|| frame_at(m.t), |f| f as i64);
        (f, format!("{} call {} t=+{:.3}s: {}", m.site, m.call, m.t - lo.boot, randdiff::vanilla::kind_text(m)))
    };
    let mut all: Vec<&randdiff::vanilla::Mismatch> = r.rows.iter().filter_map(|x| x.first.as_ref()).collect();
    all.sort_by(|a, b| a.t.total_cmp(&b.t));
    let Some(first) = all.first() else { return Ok(Ok(Vec::new())) };
    let (frame, what) = line(first);
    let mut context: Vec<String> = first.ours.iter().map(|o| format!("ours: {}", randdiff::ab::rec_line(o, lo.boot))).collect();
    context.extend(all.iter().skip(1).take(4).map(|m| line(m)).map(|(f, s)| format!("then f{f} {s}")));
    Ok(Ok(vec![First { stream: "draws", frame, what, context }]))
}

/// watch.jsonl: the first differing entity field and each static's first differing frame
/// (`statediff --watch`; windows pair by time, det/A-B by frame + offset).
fn watch_stream(c: &Ctx) -> Result<Found, String> {
    if let Err(note) = need(c.a, "watch.jsonl").and(need(c.b, "watch.jsonl")) {
        return Ok(Err(note));
    }
    let by = if c.mode == Mode::Window { watch::By::Vt(0.05) } else { watch::By::Frame(c.offset) };
    let hits = watch::firsts(&c.a.join("watch.jsonl"), &c.b.join("watch.jsonl"), &by, c.mode == Mode::Ab)?;
    Ok(Ok(hits
        .into_iter()
        .map(|(h, context)| {
            let frame = if c.mode == Mode::Window { h.ours_f } else { h.vanilla_f };
            let who = if h.prefab.is_empty() { "static".to_owned() } else { format!("{} {}", h.prefab, h.vanilla_id) };
            let what = format!("{who} {}: {} / {} (tt {:.4})", h.path, h.vanilla.as_deref().unwrap_or("-"), h.ours.as_deref().unwrap_or("-"), h.tt);
            First { stream: "watch", frame, what, context }
        })
        .collect()))
}
