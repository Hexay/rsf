//! Boot draws: vanilla's before det's start-frame InitState are initial state, pinned from the run's
//! own rand.jsonl (an observed state, not steering); exactness is required from the start frame on.
//! The cut: the last rand.jsonl call starting at the census's seeded state (its frame-0 record's
//! `s1`) is the first after InitState. Gotchas: boot starts from that same state too (Unity's initial
//! state, and a reset before LocalClock.Add; all callers taped, `RSF_TAP_RAND_SITES=*`), so earlier
//! matches are boot; the census has the state once, so nothing after the start returns to it.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::draws;

pub const PINS: &str = "boot-pins.json";
/// Ours' boot draws per gen and the sites that fell to `sim` (unpinned): det-summary fails on any.
pub const REPORT: &str = "boot.json";

/// Writes `out/boot-pins.json` (`+rsf.pins`): the outermost boot calls per site, in order.
pub fn pins(store: &Path, out: &Path) -> Result<PathBuf, String> {
    let census = store.join("det-rand.jsonl");
    let first = BufReader::new(std::fs::File::open(&census).map_err(|e| format!("{}: {e}", census.display()))?)
        .lines()
        .next()
        .and_then(Result::ok)
        .ok_or(format!("{}: empty", census.display()))?;
    let first: Value = serde_json::from_str(&first).map_err(|e| e.to_string())?;
    let state = |k: &str| serde_json::from_value::<[u32; 4]>(first[k].clone()).map_err(|e| format!("{}: first record's {k}: {e}", census.display()));
    let seeded = state("s1")?;
    if !store.join("rand.jsonl").is_file() {
        return Err(format!("{}: no rand.jsonl (boot pins); re-pin the entry", store.display()));
    }
    let recs = draws::load(&store.join("tap.jsonl").display().to_string())?;
    let cut = recs.iter().rposition(|r| r.s0 == seeded).ok_or("rand.jsonl: no call starts at the census's seeded state")?;
    let mut calls: BTreeMap<String, Vec<[u32; 8]>> = BTreeMap::new();
    for r in draws::outermost(&recs[..cut]) {
        let ([a, b, c, d], [e, f, g, h]) = (r.s0, r.s1);
        calls.entry(r.site.clone()).or_default().push([a, b, c, d, e, f, g, h]);
    }
    let p = out.join(PINS);
    std::fs::write(&p, serde_json::json!({ "draws": calls, "boot": true }).to_string()).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(p)
}

/// The first `lines` records of ours' randlog (its boot) by gen, and the `sim` ones per site.
pub fn report(randlog: &Path, lines: usize) -> Result<Value, String> {
    let f = std::fs::File::open(randlog).map_err(|e| format!("{}: {e}", randlog.display()))?;
    let (mut by_gen, mut sim) = (BTreeMap::<String, u64>::new(), BTreeMap::<String, u64>::new());
    for l in BufReader::new(f).lines().map_while(Result::ok).take(lines) {
        let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
        let Some(g) = v["gen"].as_str() else { continue };
        *by_gen.entry(g.to_owned()).or_default() += 1;
        if g == "sim" {
            *sim.entry(v["site"].as_str().unwrap_or("?").to_owned()).or_default() += 1;
        }
    }
    Ok(serde_json::json!({ "gens": by_gen, "sim": sim }))
}

pub fn count_lines(p: &Path) -> usize {
    std::fs::File::open(p).map_or(0, |f| BufReader::new(f).lines().count())
}
