//! `out/fuzz/<sig>/`: the minimized case, the original, and what failed; `report.md` groups a
//! run's findings by signature.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::campaign::Stats;
use crate::case::Case;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub sig: String,
    pub detail: String,
    pub count: u64,
    pub seeds: Vec<u64>,
    pub ops_full: usize,
    pub ops_min: usize,
    pub reproduced: bool,
}

/// Saves one finding's cases; an existing smaller minimized case is kept.
pub fn save(dir: &Path, f: &Finding, full: &Case, min: &Case) -> Result<(), String> {
    let d = dir.join(&f.sig);
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let keep = Case::load(&d.join("case.json")).is_ok_and(|old| old.ops.len() <= min.ops.len());
    if !keep {
        min.save(&d.join("case.json"))?;
        full.save(&d.join("case-full.json"))?;
        let text = format!(
            "{}\nseed {} ({} world), {} ops (from {}), reproduced: {}\nrepro: cargo run -q --profile sim -p fuzz -- repro {}\n",
            f.detail,
            full.seed,
            full.world,
            min.ops.len(),
            full.ops.len(),
            f.reproduced,
            d.join("case.json").display().to_string().replace('\\', "/"),
        );
        std::fs::write(d.join("failure.txt"), text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn merge(into: &mut BTreeMap<String, Finding>, f: Finding) {
    match into.get_mut(&f.sig) {
        Some(e) => {
            e.count += f.count;
            e.seeds.extend(f.seeds.iter().take(5));
            e.seeds.truncate(10);
            if f.ops_min < e.ops_min {
                e.ops_min = f.ops_min;
            }
        }
        None => {
            into.insert(f.sig.clone(), f);
        }
    }
}

pub fn markdown(found: &BTreeMap<String, Finding>, stats: &Stats, secs: f64, mode: &str) -> String {
    let mut s = String::new();
    _ = writeln!(s, "# fuzz report ({mode})\n");
    _ = writeln!(
        s,
        "{:.0} s: {} sims, {} episodes, {} ops ({:.0} ops/s), {} of {} joins awake; {} signatures; {} slow steps dismissed as machine load\n",
        secs,
        stats.sims,
        stats.episodes,
        stats.ops,
        stats.ops as f64 / secs.max(1e-3),
        stats.awake,
        stats.joins,
        found.len(),
        stats.slow_noise
    );
    if !found.is_empty() {
        _ = writeln!(s, "| signature | count | min ops | repro | detail |\n|---|---|---|---|---|");
        let mut v: Vec<&Finding> = found.values().collect();
        v.sort_by(|a, b| b.count.cmp(&a.count).then(a.sig.cmp(&b.sig)));
        for f in v {
            let detail: String = f.detail.chars().take(160).collect();
            _ = writeln!(
                s,
                "| `{}` | {} | {} | {} | {} |",
                f.sig,
                f.count,
                f.ops_min,
                if f.reproduced { "yes" } else { "flaky" },
                detail.replace('|', "\\|").replace('\n', " ")
            );
        }
    }
    if !stats.junk_kicks.is_empty() {
        _ = writeln!(s, "\n## Kicks the junk earned (expected rejections)\n");
        for (k, n) in &stats.junk_kicks {
            _ = writeln!(s, "- {n} × {k}");
        }
    }
    s
}
