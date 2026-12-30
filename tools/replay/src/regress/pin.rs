//! `regress pin <run-dir> <name>`: a botfarm scenario or repro run's window copied into
//! `out/regress/<name>/`, replayed once, and its numbers written as the entry's expectations.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::entry::{self, Entry, Replay};
use super::{flag, outcome, parse_flags, run};

/// Copied when present; the first two are required.
const FILES: [&str; 13] = [
    "tap.jsonl",
    "window.sav",
    "rand.jsonl",
    "probe.jsonl",
    crate::statediff::VANILLA_END,
    crate::server::CLANS_DB,
    "window.clans.db-wal",
    crate::server::BLUEPRINTS_DB,
    "window.blueprints.db-wal",
    crate::server::FILES_DB,
    "window.files.db-wal",
    super::spawn::WINDOW_NAVMESH,
    super::kicks::VANILLA_LOG,
];

pub fn pin(args: &[String]) -> Result<(), String> {
    let (pos, flags) = parse_flags(args, &["live"])?;
    let [src, name] = pos.as_slice() else {
        return Err("usage: regress pin <run-dir> <name> [--live] [--map F] [--colliders F] [--note TEXT] [--from-mark L --to-mark L]".into());
    };
    let src = Path::new(src);
    if entry::toml_path(name).exists() {
        return Err(format!("{} exists; delete it to re-pin", entry::toml_path(name).display()));
    }
    let (from_mark, to_mark) = match (flag(&flags, "from-mark"), flag(&flags, "to-mark")) {
        (Some(f), Some(t)) => (f.to_owned(), t.to_owned()),
        _ => window_marks(&src.join("tap.jsonl"))?,
    };
    let map = match flag(&flags, "map") {
        Some(m) => PathBuf::from(m),
        None => find_map(src)?,
    };
    let source_report = read_json(&src.join("replay/report.json"))?;
    let dir = entry::store(name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut files = BTreeMap::new();
    let map_name = map.file_name().and_then(|f| f.to_str()).ok_or(format!("bad map path {}", map.display()))?;
    let mut segs = super::checkpoint::seg_files(src);
    segs.extend(crate::server::emoji_files(&src.join("window.sav")));
    let copies = FILES.iter().map(|f| (src.join(f), *f)).chain([(map.clone(), map_name)]).chain(segs.iter().map(|f| (src.join(f), f.as_str())));
    for (from, to) in copies {
        if !from.exists() {
            if FILES[..2].contains(&to) {
                return Err(format!("{} missing", from.display()));
            }
            continue;
        }
        let dest = dir.join(to);
        // On btrfs this is a reflink: no extra space until one side changes.
        std::fs::copy(&from, &dest).map_err(|e| format!("{} → {}: {e}", from.display(), dest.display()))?;
        files.insert(to.to_owned(), entry::checksum(&dest)?);
    }
    let mut e = Entry {
        note: flag(&flags, "note").unwrap_or_default().to_owned(),
        source: src.display().to_string(),
        area: flag(&flags, "area").map(str::to_owned),
        rng_canary: false,
        replay: Replay {
            from_mark,
            to_mark,
            map: map_name.to_owned(),
            colliders: flag(&flags, "colliders").map(str::to_owned),
            moderators: userids(&source_report),
            console: source_report.get("console").is_some(),
            live_animals: flag(&flags, "live").is_some(),
            frame_grid: false,
            server: Vec::new(),
            save: None,
            save_end: None,
            save_mark: None,
            det: None,
        },
        files,
        expect: Default::default(),
    };
    entry::check_live(name, &e)?;
    let o = run::replay(name, &e)?;
    e.expect = outcome::baseline(&o);
    // Causes the capture's own replay had that ours no longer has: fixes since, kept fixed.
    let then = outcome::from_report(&source_report);
    e.expect.absent = then.causes.into_iter().filter(|c| !o.causes.contains(c)).collect();
    entry::save(name, &e)?;
    println!(
        "pinned {name}: {} (at capture: {}/{} differ, {} probes≠); {} fixed cause(s) must stay absent",
        outcome::summary(&o),
        then.differ,
        then.actions,
        then.unequal_probes,
        e.expect.absent.len()
    );
    Ok(())
}

fn read_json(p: &Path) -> Result<Value, String> {
    let s = std::fs::read_to_string(p).map_err(|e| format!("{}: {e} (the run's own replay report)", p.display()))?;
    serde_json::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))
}

/// Botfarm passes every bot as a moderator; the replayed members are the ones that matter.
fn userids(report: &Value) -> Vec<u64> {
    let mut ids: Vec<u64> = report["connections"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|c| c["userid"].as_u64())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The capture's first `start-<n>` marker and its `end-<n>`.
fn window_marks(tap: &Path) -> Result<(String, String), String> {
    let f = std::fs::File::open(tap).map_err(|e| format!("{}: {e}", tap.display()))?;
    for line in BufReader::new(f).lines() {
        let line = line.map_err(|e| format!("{}: {e}", tap.display()))?;
        if !line.contains("\"mark\"") {
            continue;
        }
        if let Ok(rsf_net::tap::Line::Mark { label, .. }) = rsf_net::tap::parse_line(&line)
            && let Some(n) = label.strip_prefix("start-")
        {
            return Ok((label.clone(), format!("end-{n}")));
        }
    }
    Err(format!("{}: no start-<n> marker; pass --from-mark/--to-mark", tap.display()))
}

/// The `.map` botfarm copied beside its vanilla's output (`<run-dir>/../vanilla*/`).
fn find_map(src: &Path) -> Result<PathBuf, String> {
    let parent = src.parent().unwrap_or(Path::new("."));
    let rd = std::fs::read_dir(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let mut dirs: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .filter(|d| d.file_name().to_string_lossy().starts_with("vanilla") && d.path().is_dir())
        .map(|d| d.path())
        .collect();
    dirs.sort();
    dirs.iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.filter_map(Result::ok).map(|f| f.path()))
        .find(|p| p.extension().is_some_and(|x| x == "map"))
        .ok_or(format!("no .map in {}/vanilla*/; pass --map", parent.display()))
}
