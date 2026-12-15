//! Det entries (`crate::det`): `regress pin-det` makes one from a det run, `regress det-summary`
//! prints the yardstick: exact scenarios and the exact prefix per scenario.

use std::collections::BTreeMap;
use std::path::Path;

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

/// `regress det-summary [name…]`: per det entry this binary's cached outcome (`regress run` makes
/// it) and the newest own run's first divergence, matched against the known causes.
pub fn summary(args: &[String]) -> Result<u8, String> {
    let (only, _) = parse_flags(args, &[])?;
    let names: Vec<String> = if only.is_empty() { entry::names()? } else { only };
    let (mut total, mut exact, mut missing) = (0, 0, Vec::new());
    let (mut prefix_sum, mut frames_sum) = (0u64, 0u64);
    let mut by_owner: BTreeMap<&str, usize> = BTreeMap::new();
    let mut boot_sim = Vec::new();
    for name in &names {
        let e = entry::load(name)?;
        if e.replay.det.is_none() {
            continue;
        }
        total += 1;
        let Some(o) = cache::key(name, &e).ok().and_then(|k| cache::get(name, &k)) else {
            missing.push(name.clone());
            continue;
        };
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
        let first = first_divergence(name);
        let k = known::find(&first);
        *by_owner.entry(k.map_or("new", |k| k.owner)).or_default() += 1;
        let tag = k.map_or("NEW".to_owned(), |k| format!("known {}: {}", k.owner, k.what));
        println!("prefix  {name:<28} {p:>6}/{n:<6} {state:>5} state≠  {}  [{tag}]", first.lines().next().unwrap_or("-"));
    }
    if !missing.is_empty() {
        println!("not run by this binary ({}): replay regress run {}", missing.len(), missing.join(" "));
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

/// The newest own run's first divergence and its context (report.json `det.first`), else "-".
fn first_divergence(name: &str) -> String {
    let report = rundir::newest_own(&entry::store(name))
        .ok()
        .and_then(|d| std::fs::read_to_string(d.join("report.json")).ok())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let Some(f) = report.as_ref().map(|r| &r["det"]["first"]).filter(|f| !f.is_null()) else {
        return "end save only".into();
    };
    let ctx: Vec<&str> = f["context"].as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(Value::as_str).collect();
    format!("{} f{}: {}\n{}", f["stream"].as_str().unwrap_or("-"), f["frame"], f["what"].as_str().unwrap_or("-"), ctx.join("\n"))
}
