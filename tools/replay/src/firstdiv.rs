//! `replay firstdiv <vanilla det dir | ours A dir> <ours dir> [--offset N] [--pos-tol M] [--names F]`:
//! every frame-stamped det stream both dirs hold, each stream's first divergence and the earliest
//! overall with a few records around it. Ours' frame = vanilla's + `--offset` (1; 0 for A/B).
//! Exit 0 when nothing differs. See docs/net/REPLAY.md § First divergence.
//!
//! A stream is one [`STREAMS`] entry: it reads its files from both dirs and returns its first
//! divergences in vanilla's frames, or a note why it was skipped.

use std::path::Path;
use std::process::ExitCode;

use capdiff::names::Names;

use crate::randdiff;
use crate::regress::{flag, parse_flags};
use crate::spawndiff::first::{First, firsts};

pub struct Ctx<'a> {
    pub a: &'a Path,
    pub b: &'a Path,
    /// Two of ours' runs (the first dir has a randlog, no census).
    pub ab: bool,
    pub offset: i64,
    pub tol: f32,
    pub pool: Names,
}

/// `Err` = skipped, with why.
type Found = Result<Vec<First>, String>;

/// TODO: watch.jsonl (fix-tool5, statediff/watch/load.rs): first (frame, entity, field) whose leaves differ.
type Stream = fn(&Ctx) -> Result<Found, String>;

const STREAMS: &[(&str, Stream)] =&[("spawns", spawns), ("draws", draws)];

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

fn run(args: &[String]) -> Result<bool, String> {
    let (pos, flags) = parse_flags(args, &[])?;
    let [a, b] = pos.as_slice() else {
        return Err("usage: replay firstdiv <vanilla det dir | ours A dir> <ours dir> [--offset N] [--pos-tol M] [--names F]".into());
    };
    let (a, b) = (Path::new(a), Path::new(b));
    let ab = !a.join("det-rand.jsonl").exists() && a.join("randlog.jsonl").exists();
    let offset = flag(&flags, "offset").map_or(Ok(if ab { 0 } else { 1 }), str::parse).map_err(|e| format!("--offset: {e}"))?;
    let tol = flag(&flags, "pos-tol").map_or(Ok(0.01), str::parse).map_err(|e| format!("--pos-tol: {e}"))?;
    let default_names = format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH);
    let pool = Names::load(flag(&flags, "names").unwrap_or(&default_names)).unwrap_or_default();
    let ctx = Ctx { a, b, ab, offset, tol, pool };
    println!("firstdiv: {} / {} (ours frame = {} + {offset})", a.display(), b.display(), if ab { "A's" } else { "vanilla's" });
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

/// det-spawns.jsonl: takes, parent, position, reparent, kills (`spawndiff`).
fn spawns(c: &Ctx) -> Result<Found, String> {
    let (sa, sb) = (c.a.join("det-spawns.jsonl"), c.b.join("det-spawns.jsonl"));
    match (sa.exists(), sb.exists()) {
        (true, true) => Ok(Ok(firsts(&sa, &sb, c.offset, c.tol, &c.pool)?)),
        (false, _) => Ok(Err(format!("no det-spawns.jsonl in {}", c.a.display()))),
        _ => Ok(Err(format!("no det-spawns.jsonl in {}", c.b.display()))),
    }
}

/// Draws: vanilla's det-rand.jsonl census against ours' randlog, or ours A/B (`randdiff`).
fn draws(c: &Ctx) -> Result<Found, String> {
    let ours = c.b.join("randlog.jsonl");
    if !ours.exists() {
        return Ok(Err(format!("no randlog.jsonl in {}", c.b.display())));
    }
    if c.ab {
        let (la, lb) = (randdiff::load(&c.a.join("randlog.jsonl"))?, randdiff::load(&ours)?);
        let d = randdiff::ab::diff(&la, &lb);
        let Some(p) = d.first.as_ref() else { return Ok(Ok(Vec::new())) };
        let frame = p.a.as_ref().or(p.b.as_ref()).and_then(|r| r.frame).unwrap_or(0) as i64;
        let side = |r: &Option<randdiff::Rec>| r.as_ref().map_or("-".to_owned(), |r| randdiff::ab::rec_line(r, la.boot));
        let what = format!("{:?} at draw {}: A {} / B {}", p.kind, p.index, side(&p.a), side(&p.b));
        let context = d.render().0.lines().take(6).map(str::to_owned).collect();
        return Ok(Ok(vec![First { stream: "draws", frame: frame - c.offset, what, context }]));
    }
    let census = c.a.join("det-rand.jsonl");
    if !census.exists() {
        let hint = if c.a.join("rand.jsonl").exists() { " (rand.jsonl is time-stamped: replay randdiff)" } else { "" };
        return Ok(Err(format!("no det-rand.jsonl in {}{hint}", c.a.display())));
    }
    let (text, json, _) = randdiff::det::diff(&census, &randdiff::load(&ours)?, c.offset, i64::MAX)?;
    let Some(frame) = json["first"]["frame"].as_i64() else { return Ok(Ok(Vec::new())) };
    let mut lines = text.lines().map(str::to_owned);
    let what = lines.next().unwrap_or_default();
    Ok(Ok(vec![First { stream: "draws", frame, what, context: lines.take(5).collect() }]))
}
