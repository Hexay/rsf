//! Det entries (`crate::det`): `regress pin-det` makes one from a det run, `regress det-summary`
//! prints the yardstick: exact scenarios and the exact prefix per scenario.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::entry::{self, Entry, Replay};
use super::spawn::WINDOW_NAVMESH;
use super::{cache, flag, outcome, parse_flags, run, rundir};
use crate::det::{META, OPTIONAL, REQUIRED, Spec, WORLD, known};

/// `regress pin-det <det run dir> <name> --world <boot .sav> --map F [--note T] [--area A] [--colliders F]`.
pub fn pin(args: &[String]) -> Result<(), String> {
    let (pos, flags) = parse_flags(args, &[])?;
    let [src, name] = pos.as_slice() else {
        return Err("usage: regress pin-det <det run dir> <name> --world <boot .sav> --map F [--note T] [--area A] [--colliders F]".into());
    };
    let src = Path::new(src);
    if entry::toml_path(name).exists() {
        return Err(format!("{} exists; delete it to re-pin", entry::toml_path(name).display()));
    }
    let need = |k: &str| flag(&flags, k).map(Path::new).ok_or(format!("--{k} required"));
    let (world, map) = (need("world")?, need("map")?);
    let meta: Value = serde_json::from_str(&std::fs::read_to_string(src.join(META)).map_err(|e| format!("{}: {e}", src.join(META).display()))?)
        .map_err(|e| format!("{META}: {e}"))?;
    if meta["endsave"] != "boundary" {
        return Err(format!("{}: the end save must be RSF_DET_ENDSAVE=boundary (tools/det-record.sh)", src.display()));
    }
    let spec: Spec = serde_json::from_value(meta.clone()).map_err(|e| format!("{META}: {e}"))?;
    all_rand_sites(src, &meta)?;
    let map_name = map.file_name().and_then(|f| f.to_str()).ok_or(format!("bad map path {}", map.display()))?;
    let dir = entry::store(name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // the boot save's navmesh cache: what vanilla's det run loaded (NAVCACHE), ours' live AI's mesh
    let navmesh = (!spec.no_navmesh()).then(|| (std::path::PathBuf::from(format!("{}.navmesh", world.display())), WINDOW_NAVMESH));
    let copies = REQUIRED.iter().chain(&OPTIONAL).map(|f| (src.join(f), *f)).chain([(world.to_owned(), WORLD), (map.to_owned(), map_name)]).chain(navmesh);
    let mut files = BTreeMap::new();
    for (from, to) in copies {
        if !from.exists() {
            if OPTIONAL.contains(&to) {
                continue;
            }
            return Err(format!("{} missing", from.display()));
        }
        let dest = dir.join(to);
        std::fs::copy(&from, &dest).map_err(|e| format!("{} → {}: {e}", from.display(), dest.display()))?;
        files.insert(to.to_owned(), entry::checksum(&dest)?);
    }
    let owners = meta["owners"].as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(Value::as_u64).collect();
    let mut e = Entry {
        note: flag(&flags, "note").unwrap_or_default().to_owned(),
        source: src.display().to_string(),
        area: flag(&flags, "area").map(str::to_owned),
        rng_canary: true,
        replay: Replay {
            from_mark: "start".into(),
            to_mark: "end".into(),
            map: map_name.to_owned(),
            colliders: flag(&flags, "colliders").map(str::to_owned),
            moderators: owners,
            console: false,
            live_animals: false,
            frame_grid: false,
            // det-record CONVARS: vanilla ran with them, so ours does
            server: meta["convars"].as_str().filter(|s| !s.is_empty()).map(|s| vec![s.to_owned()]).unwrap_or_default(),
            save: None,
            save_end: None,
            save_mark: None,
            det: Some(spec),
        },
        files,
        expect: Default::default(),
    };
    let o = run::replay(name, &e)?;
    e.expect = outcome::baseline(&o);
    entry::save(name, &e)?;
    println!("pinned {name}: {}", outcome::summary(&o));
    Ok(())
}

/// The run dirs a `regress run` output names, by entry (`PASS|FAIL <name> … <run dir>`; a cached line names none).
fn run_dirs(text: &str) -> BTreeMap<String, PathBuf> {
    text.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let (Some("PASS" | "FAIL"), Some(name), Some(dir)) = (w.next(), w.next(), w.last()) else { return None };
            dir.starts_with("out/regress/").then(|| (name.to_owned(), PathBuf::from(dir)))
        })
        .collect()
}

/// Where each det entry's numbers come from: this binary's cache, or the run dirs one `regress run` output names.
enum Source {
    Cache,
    Runs(BTreeMap<String, PathBuf>),
}

/// `regress det-summary [name…] [--from <regress run output>]`: per det entry its outcome and first divergence,
/// matched against the known causes. By default the outcome is this binary's cached one (`regress run` makes it) and
/// the divergence its newest own run's, only when that run is this binary's. `--from` (a proof's
/// `out/ab-runs/<stamp>/b.regress.txt`) reads both from the run dirs it names, which must all be one binary's
/// (their `binary` file, `cache::binary_id`); anything else is refused, never summarized.
pub fn summary(args: &[String]) -> Result<u8, String> {
    let (only, flags) = parse_flags(args, &[])?;
    let source = match flag(&flags, "from") {
        Some(f) => Source::Runs(run_dirs(&std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?)),
        None => Source::Cache,
    };
    let names: Vec<String> = match (&source, only.is_empty()) {
        (_, false) => only,
        (Source::Runs(dirs), true) => dirs.keys().cloned().collect(),
        (Source::Cache, true) => entry::names()?,
    };
    let (mut total, mut rows, mut missing, mut ids) = (0, Vec::new(), Vec::new(), BTreeMap::<String, Vec<String>>::new());
    for name in &names {
        let e = entry::load(name)?;
        if e.replay.det.is_none() {
            continue;
        }
        total += 1;
        let got = match &source {
            Source::Cache => cache::key(name, &e).ok().and_then(|k| cache::get(name, &k)).map(|o| {
                let own = rundir::newest_own(&entry::store(name)).ok().filter(|d| stamp(d).is_some_and(|s| cache::binary_id(&e).is_ok_and(|id| id == s)));
                (o, own.and_then(|d| report(&d)).map(|r| divergence(&r)))
            }),
            Source::Runs(dirs) => dirs.get(name).and_then(|d| Some((d, report(d)?))).map(|(d, r)| {
                ids.entry(stamp(d).unwrap_or_else(|| UNSTAMPED.into())).or_default().push(name.clone());
                (outcome::from_report(&r), Some(divergence(&r)))
            }),
        };
        match got {
            Some((o, first)) => rows.push((name.clone(), o, first)),
            None => missing.push(name.clone()),
        }
    }
    one_binary(&ids)?;
    let (mut exact, mut prefix_sum, mut frames_sum) = (0, 0u64, 0u64);
    let mut by_owner: BTreeMap<&str, usize> = BTreeMap::new();
    let mut boot_sim = Vec::new();
    for (name, o, first) in rows {
        if let Some(k) = o.det_boot_sim.filter(|&k| k > 0) {
            boot_sim.push(format!("{name} ({k})"));
        }
        let (p, n) = (o.det_prefix.unwrap_or(0), o.det_frames.unwrap_or(0));
        prefix_sum += p;
        frames_sum += n;
        let state = o.state_diffs.unwrap_or(0);
        if p == n && state == 0 {
            exact += 1;
            println!("EXACT   {name:<28} {n} frames");
            continue;
        }
        let Some(first) = first else {
            *by_owner.entry("unknown").or_default() += 1;
            println!("prefix  {name:<28} {p:>6}/{n:<6} {state:>5} state≠  -  [no run dir of this binary: replay regress run --fresh {name}]");
            continue;
        };
        let k = known::find(&first);
        *by_owner.entry(k.map_or("new", |k| k.owner)).or_default() += 1;
        let tag = k.map_or("NEW".to_owned(), |k| format!("known {}: {}", k.owner, k.what));
        println!("prefix  {name:<28} {p:>6}/{n:<6} {state:>5} state≠  {}  [{tag}]", first.lines().next().unwrap_or("-"));
    }
    if !missing.is_empty() {
        let why = match source {
            Source::Cache => "not run by this binary",
            Source::Runs(_) => "no run dir in --from (a cached line, or pruned)",
        };
        println!("{why} ({}): replay regress run {}", missing.len(), missing.join(" "));
    }
    let pct = if frames_sum == 0 { 0.0 } else { 100.0 * prefix_sum as f64 / frames_sum as f64 };
    println!("det: {exact} of {total} scenarios exact; exact prefix {prefix_sum}/{frames_sum} frames ({pct:.1}%)");
    if !by_owner.is_empty() {
        println!("first divergences by owner: {}", by_owner.iter().map(|(o, n)| format!("{o} {n}")).collect::<Vec<_>>().join(", "));
    }
    if !boot_sim.is_empty() {
        // boot draws are pinned from vanilla's own run (DET.md § Boot): a sim one is a pin that didn't take
        eprintln!("det-summary: FAIL: boot draws fell to gen sim (unpinned) in {}; see report.txt BOOT", boot_sim.join(", "));
        return Ok(1);
    }
    Ok(0)
}

/// RandTap logged every UnityEngine.Random caller (`RSF_TAP_RAND_SITES='*'`): det-meta `rand_sites`,
/// or, for a recording older than that key, its server.log's `[rsf-tap] rand *:` line. A curated-sites
/// rand.jsonl (before 09e7b9c85) lacks most census draws: the boot pins and the census can't use it.
fn all_rand_sites(src: &Path, meta: &Value) -> Result<(), String> {
    let logged = || std::fs::read(src.join("server.log")).is_ok_and(|b| b.windows(16).any(|w| w == b"[rsf-tap] rand *"));
    match meta["rand_sites"].as_str() {
        Some("*") => Ok(()),
        None if logged() => Ok(()),
        s => Err(format!("{}: rand.jsonl logged {} sites, not every caller: re-record it (tools/det-record.sh)", src.display(), s.unwrap_or("curated"))),
    }
}

const UNSTAMPED: &str = "none (made before run dirs named their binary)";

/// `ids` (binary id → entries whose run dirs it made) names exactly one binary, else why not.
fn one_binary(ids: &BTreeMap<String, Vec<String>>) -> Result<(), String> {
    if ids.len() <= 1 && !ids.contains_key(UNSTAMPED) {
        return Ok(());
    }
    let short = |id: &str| id.split(' ').map(|s| &s[..s.len().min(12)]).collect::<Vec<_>>().join(" ");
    let each: Vec<String> = ids.iter().map(|(id, n)| format!("{} ({}: {}…)", short(id), n.len(), n[0])).collect();
    Err(format!("det-summary: the run dirs aren't one binary's, refused: {}", each.join("; ")))
}

fn report(run: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(run.join("report.json")).ok()?).ok()
}

/// The run dir's `cache::BINARY` id; none in a dir made before run dirs carried it.
fn stamp(run: &Path) -> Option<String> {
    std::fs::read_to_string(run.join(cache::BINARY)).ok().map(|s| s.trim().to_owned())
}

/// A run's first divergence and its context (report.json `det.first`).
fn divergence(report: &Value) -> String {
    let f = &report["det"]["first"];
    if f.is_null() {
        return "end save only".into();
    }
    let ctx: Vec<&str> = f["context"].as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(Value::as_str).collect();
    format!("{} f{}: {}\n{}", f["stream"].as_str().unwrap_or("-"), f["frame"], f["what"].as_str().unwrap_or("-"), ctx.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_dirs_are_read_from_judged_lines_only() {
        let text = "PASS    det-a    det prefix 34/6201 [230.7s] out/regress/det-a/last-rf-x-1\n\
                    FAIL    det-b    det prefix 1/9 — WORSE: x [5.0s] out/regress/det-b/last-rf-x-1\n\
                    PASS    det-c    det prefix 9/9 [0.0s cached]\nERROR   det-d    replay timed out\n";
        let d = run_dirs(text);
        assert_eq!(d.keys().collect::<Vec<_>>(), ["det-a", "det-b"]);
        assert_eq!(d["det-b"], PathBuf::from("out/regress/det-b/last-rf-x-1"));
    }

    #[test]
    fn a_summary_over_two_binaries_or_unstamped_run_dirs_is_refused() {
        let ids = |v: &[(&str, &str)]| v.iter().fold(BTreeMap::<String, Vec<String>>::new(), |mut m, (id, n)| {
            m.entry((*id).into()).or_default().push((*n).into());
            m
        });
        assert!(one_binary(&ids(&[])).is_ok());
        assert!(one_binary(&ids(&[("a p", "e1"), ("a p", "e2")])).is_ok());
        assert!(one_binary(&ids(&[("a p", "e1"), ("b p", "e2")])).is_err());
        assert!(one_binary(&ids(&[(UNSTAMPED, "e1")])).is_err());
    }
}
