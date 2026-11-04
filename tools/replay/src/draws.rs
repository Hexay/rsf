//! Vanilla's `UnityEngine.Random` states per call of a curated method — `rand.jsonl` beside the
//! capture (tools/tap RandTap) — into the pins' `draws`: site → `[s0, s1]` (8 words) per call in
//! the life, in order (rsf_server::rand replays Unity's generator from them). Older captures have
//! no rand.jsonl: no draws.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::plan::{Life, Plan};

#[derive(Debug, Clone, Deserialize)]
pub struct Rec {
    /// Capture time (unix seconds), as the tap's packets.
    pub t: f64,
    pub site: String,
    /// Recorded calls already open around this one.
    #[serde(default)]
    pub depth: u32,
    pub s0: [u32; 4],
    pub s1: [u32; 4],
}

/// Records are written as calls end, so a call's descendants are the run of records just before
/// it with a greater depth. A descendant of the same site (`SpawnIntoContainer` recursing) is
/// dropped: the encloser's call already spans its draws, and its record would open first.
pub fn outermost(recs: &[Rec]) -> Vec<&Rec> {
    let mut keep = vec![true; recs.len()];
    for (i, e) in recs.iter().enumerate() {
        for j in (0..i).rev() {
            if recs[j].depth <= e.depth {
                break;
            }
            if recs[j].site == e.site {
                keep[j] = false;
            }
        }
    }
    recs.iter().zip(keep).filter_map(|(r, k)| k.then_some(r)).collect()
}

/// The call records of `rand.jsonl` next to `capture`, in file order; empty when there is none.
/// The calibration line (`cal`) and anything else without a `site` is skipped.
pub fn load(capture: &str) -> Result<Vec<Rec>, String> {
    let path = Path::new(capture).with_file_name("rand.jsonl");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if !line.contains("\"site\"") {
            continue;
        }
        out.push(serde_json::from_str(line).map_err(|e| format!("{}:{}: {e}", path.display(), i + 1))?);
    }
    Ok(out)
}

/// The life's calls per site, in order.
pub fn for_life(recs: &[Rec], plan: &Plan, life: &Life) -> BTreeMap<String, Vec<[u32; 8]>> {
    let mut out: BTreeMap<String, Vec<[u32; 8]>> = BTreeMap::new();
    for r in outermost(recs) {
        let t = r.t - plan.session.start;
        if t >= life.finish_loading && t < life.end {
            let [a, b, c, d] = r.s0;
            let [e, f, g, h] = r.s1;
            out.entry(r.site.clone()).or_default().push([a, b, c, d, e, f, g, h]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_site_records_and_skips_the_calibration_line() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("rsf-draws-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let text = "{\"t\":1.0,\"cal\":[{\"op\":\"value\",\"v\":[1],\"s\":[1,2,3,4]}]}\n\
                    {\"t\":2.5,\"site\":\"AimConeUtil.GetModifiedAimConeDirection\",\"depth\":0,\"s0\":[1,2,3,4],\"s1\":[5,6,7,8]}\n";
        std::fs::write(dir.join("rand.jsonl"), text).map_err(|e| e.to_string())?;
        let recs = load(&dir.join("tap.jsonl").display().to_string())?;
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(recs.len(), 1);
        assert_eq!((recs[0].site.as_str(), recs[0].s0, recs[0].s1), ("AimConeUtil.GetModifiedAimConeDirection", [1, 2, 3, 4], [5, 6, 7, 8]));
        Ok(())
    }

    fn rec(site: &str, depth: u32, n: u32) -> Rec {
        Rec { t: 0.0, site: site.into(), depth, s0: [n; 4], s1: [n; 4] }
    }

    #[test]
    fn same_site_descendants_are_dropped_other_sites_kept() {
        // SpawnLoot(0) > PopulateLoot(1) > Into(2) > Into(3), then a later Into(0) on its own.
        let recs = [rec("Into", 3, 1), rec("Into", 2, 2), rec("Populate", 1, 3), rec("SpawnLoot", 0, 4), rec("Into", 0, 5)];
        let kept: Vec<u32> = outermost(&recs).iter().map(|r| r.s0[0]).collect();
        assert_eq!(kept, [2, 3, 4, 5]);
    }
}
