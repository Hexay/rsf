//! `regress checkpoint <entry> --before <secs | #action> | --at-firstdiv [--span S]`: a short
//! derived entry `<entry>@<k>` that opens at vanilla's checkpoint save `seg-<k>.sav` (botfarm /
//! repro `--segment K`) and runs to the window's end (or the first boundary `S` s on), so a fix
//! loop replays only the part after the divergence (docs/net/REPLAY.md § Checkpoints).
//! `regress compare <entry@k>`: its newest run against the parent's over the same span.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

use super::entry::{self, Entry};
use super::{flag, outcome, parse_flags, run, span};

/// Boundaries vanilla saved (`botfarm/src/segments.rs`).
const SEGMENTS: &str = "segments.json";

fn seg_sav(k: usize) -> String {
    format!("seg-{k}.sav")
}

/// A run dir's checkpoint files (`segments.json` + each `seg-<k>.sav` it lists), for `pin`.
pub fn seg_files(src: &Path) -> Vec<String> {
    let ks = boundaries(src).unwrap_or_default();
    let files = ks.into_iter().map(seg_sav).filter(|f| src.join(f).is_file());
    std::iter::once(SEGMENTS.to_owned()).filter(|f| src.join(f).is_file()).chain(files).collect()
}

fn boundaries(dir: &Path) -> Option<Vec<usize>> {
    serde_json::from_str(&std::fs::read_to_string(dir.join(SEGMENTS)).ok()?).ok()
}

/// Every marker in the capture: label → tap time.
fn marks(tap: &Path) -> Result<BTreeMap<String, f64>, String> {
    let f = std::fs::File::open(tap).map_err(|e| format!("{}: {e}", tap.display()))?;
    let mut out = BTreeMap::new();
    for line in BufReader::new(f).lines() {
        let line = line.map_err(|e| format!("{}: {e}", tap.display()))?;
        if !line.contains("\"mark\"") {
            continue;
        }
        if let Ok(rsf_net::tap::Line::Mark { t, label, .. }) = rsf_net::tap::parse_line(&line) {
            out.entry(label).or_insert(t);
        }
    }
    Ok(out)
}

/// The parent's newest run report (the action numbers and first divergence come from it).
fn parent_report(name: &str) -> Result<Value, String> {
    let dir = span::newest_run(&entry::store(name)).ok_or(format!("no run of {name} yet: `replay regress run --fresh {name}` first"))?;
    span::load(&dir.join("report.json"))
}

fn action_base(c: &Value) -> f64 {
    c["start"].as_f64().unwrap_or(0.0) + c["report"]["window"][0].as_f64().unwrap_or(0.0)
}

/// `--before`'s tap time: seconds after the window's start marker, or `#N` = action N (of
/// `--user U`, else of the first connection that has it) in the parent's newest run.
fn target(name: &str, before: &str, user: Option<u64>, start: f64) -> Result<f64, String> {
    let Some(n) = before.strip_prefix('#') else {
        return before.parse::<f64>().map(|s| start + s).map_err(|e| format!("--before {before}: {e}"));
    };
    let n: u64 = n.parse().map_err(|e| format!("--before {before}: {e}"))?;
    let r = parent_report(name)?;
    let conns = r["connections"].as_array().cloned().unwrap_or_default();
    conns
        .iter()
        .filter(|c| user.is_none_or(|u| c["userid"].as_u64() == Some(u)))
        .find_map(|c| {
            let a = c["report"]["actions"].as_array()?.iter().find(|a| a["n"].as_u64() == Some(n))?;
            Some(action_base(c) + a["vanilla_t"].as_f64()?)
        })
        .ok_or(format!("no action #{n} in {name}'s newest run"))
}

/// `--at-firstdiv`: the parent's newest run's earliest divergence, tap clock: a connection's first
/// differing action or ForcePosition, or firstdiv's draws stream (its first pinned-call mismatch).
fn first_divergence(name: &str, start: f64) -> Result<f64, String> {
    let r = parent_report(name)?;
    let conns = r["connections"].as_array().cloned().unwrap_or_default();
    let action = conns.iter().filter_map(|c| Some(action_base(c) + c["first_divergence"]["vanilla_t"].as_f64()?)).min_by(f64::total_cmp);
    let run = span::newest_run(&entry::store(name));
    let draw = run.and_then(|run| first_draw(&entry::store(name), &run, start).inspect_err(|e| println!("firstdiv draws: {e}")).ok().flatten());
    if let Some(t) = draw {
        println!("firstdiv draws: first mismatch at +{:.2}s", t - start);
    }
    action.into_iter().chain(draw).min_by(f64::total_cmp).ok_or(format!("{name}'s newest run has no divergence"))
}

/// The first pinned draw inside the window that parts from vanilla (`firstdiv` window draws), on
/// vanilla's clock (rand.jsonl also holds the draws before the window).
fn first_draw(store: &Path, run: &Path, start: f64) -> Result<Option<f64>, String> {
    use crate::randdiff;
    let (lv, lo) = (randdiff::load(&store.join("rand.jsonl"))?, randdiff::load(&run.join("randlog.jsonl"))?);
    let r = randdiff::vanilla::diff(&lv, &lo, &run.join("pins.json"), randdiff::vanilla::TOL)?;
    let off = r.offset.unwrap_or(0.0);
    Ok(r.rows.iter().filter_map(|x| x.first.as_ref()).map(|m| m.t - off).filter(|&t| t >= start).min_by(f64::total_cmp))
}

pub fn checkpoint(args: &[String]) -> Result<(), String> {
    let (pos, flags) = parse_flags(args, &["at-firstdiv"])?;
    let [name] = pos.as_slice() else {
        return Err("usage: regress checkpoint <entry> (--before <secs | #action> [--user U] | --at-firstdiv) [--span S]".into());
    };
    let e = entry::load(name)?;
    let store = entry::store(name);
    let ks = boundaries(&store).ok_or(format!("{} has no {SEGMENTS}: capture with `--segment K` and re-pin", store.display()))?;
    let n = e.replay.from_mark.strip_prefix("start-").ok_or(format!("{name}: from_mark {} is not a window start", e.replay.from_mark))?;
    let m = marks(&store.join("tap.jsonl"))?;
    let start = *m.get(&e.replay.from_mark).ok_or("no start marker in tap.jsonl")?;
    let at = match (flag(&flags, "before"), flag(&flags, "at-firstdiv")) {
        (Some(b), _) => target(name, b, flag(&flags, "user").map(str::parse).transpose().map_err(|e| format!("--user: {e}"))?, start)?,
        (None, Some(_)) => first_divergence(name, start)?,
        (None, None) => return Err("checkpoint needs --before or --at-firstdiv".into()),
    };
    // the re-sync's own head must end before the target
    let seg_t = |k: usize| m.get(&format!("seg-{n}-{k}")).copied();
    let k = ks.iter().copied().filter(|&k| seg_t(k).is_some_and(|t| t + span::HEAD <= at) && store.join(seg_sav(k)).is_file()).max();
    let k = k.ok_or(format!("no checkpoint ≥ {} s before +{:.2}s: replay the whole entry", span::HEAD, at - start))?;
    let t0 = seg_t(k).unwrap_or(start);
    let end = match flag(&flags, "span").map(str::parse::<f64>).transpose().map_err(|e| format!("--span: {e}"))? {
        Some(s) => ks.iter().copied().filter(|&j| j > k).find(|&j| m.get(&format!("segend-{n}-{j}")).is_some_and(|&t| t >= t0 + s) && store.join(seg_sav(j)).is_file()),
        None => None,
    };
    let derived = match end {
        Some(j) => format!("{name}@{k}-{j}"),
        None => format!("{name}@{k}"),
    };
    let mut d = e.clone();
    d.source = format!("{name} (checkpoint {k}, +{:.2}s)", t0 - start);
    d.note = format!("checkpoint {k} of {name}: +{:.2}s → {}", t0 - start, end.map_or("window end".into(), |j| format!("boundary {j}")));
    d.area = Some(e.area.clone().unwrap_or_else(|| entry::default_area(name).to_owned()));
    d.replay.from_mark = format!("seg-{n}-{k}");
    d.replay.save = Some(seg_sav(k));
    if let Some(j) = end {
        d.replay.to_mark = format!("segend-{n}-{j}");
        d.replay.save_end = Some(seg_sav(j));
        d.replay.save_mark = Some(format!("segend-{n}-{j}"));
    }
    let keep = |f: &String| !(f.starts_with("seg-") && f.ends_with(".sav")) || Some(f) == d.replay.save.as_ref() || Some(f) == d.replay.save_end.as_ref();
    d.files = e.files.iter().filter(|(f, _)| keep(f) && f.as_str() != SEGMENTS).map(|(f, s)| (f.clone(), s.clone())).collect();
    if !d.files.contains_key(&seg_sav(k)) {
        return Err(format!("{name} pinned without {}: re-pin it", seg_sav(k)));
    }
    let dstore = entry::store(&derived);
    std::fs::create_dir_all(&dstore).map_err(|err| format!("{}: {err}", dstore.display()))?;
    for f in d.files.keys() {
        let (from, to) = (store.join(f), dstore.join(f));
        _ = std::fs::remove_file(&to);
        // reflink on btrfs
        std::fs::copy(&from, &to).map_err(|err| format!("{} → {}: {err}", from.display(), to.display()))?;
    }
    if store.join(super::kicks::VANILLA_LOG).is_file() {
        _ = std::fs::copy(store.join(super::kicks::VANILLA_LOG), dstore.join(super::kicks::VANILLA_LOG));
    }
    println!("checkpoint {k} at +{:.2}s (target +{:.2}s) → {derived}: replaying once", t0 - start, at - start);
    let t = std::time::Instant::now();
    let (o, last) = run::replay_in(&derived, &d, "", "")?;
    d.expect = outcome::baseline(&o);
    entry::save(&derived, &d)?;
    println!("{derived}: {} [{:.1}s] — ceilings from this run; run it as `replay regress run --fresh {derived}`", outcome::summary(&o), t.elapsed().as_secs_f64());
    print_compare(name, &last);
    Ok(())
}

/// The span check against the parent's newest run, when there is one.
fn print_compare(parent: &str, part_run: &Path) {
    let whole = span::newest_run(&entry::store(parent)).map(|d| span::load(&d.join("report.json")));
    match (whole, span::load(&part_run.join("report.json"))) {
        (Some(Ok(w)), Ok(p)) => {
            println!("vs {parent}: {}", span::render(&span::compare(&w, &p)));
            let st = |r: &Value| r["state"]["totals"]["differences"].as_u64().map_or("-".into(), |n| n.to_string());
            println!("end state≠: part {} / whole {}", st(&p), st(&w));
        }
        (None, _) => println!("vs {parent}: no run of it to compare (`regress run --fresh {parent}`)"),
        (Some(Err(err)), _) | (_, Err(err)) => println!("vs {parent}: {err}"),
    }
}

/// `regress compare <entry@k>`: its newest run against the parent's.
pub fn compare(args: &[String]) -> Result<(), String> {
    let (pos, _) = parse_flags(args, &[])?;
    let [name] = pos.as_slice() else { return Err("usage: regress compare <entry@k>".into()) };
    let (parent, _) = name.split_once('@').ok_or("compare takes a checkpoint entry (<entry>@<k>)")?;
    let _: Entry = entry::load(name)?;
    let part = span::newest_run(&entry::store(name)).ok_or(format!("no run of {name} yet"))?;
    print_compare(parent, &part);
    Ok(())
}
