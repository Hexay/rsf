//! Boot draws: vanilla's before det's start-frame InitState are initial state, pinned from the run's
//! own rand.jsonl (an observed state, not steering); exactness is required from the start frame on.
//! The cut: the last rand.jsonl call starting at the census's seeded state (its frame-0 record's
//! `s1`) is the first after InitState. Gotchas: boot starts from that same state too (Unity's initial
//! state, and a reset before LocalClock.Add; all callers taped, `RSF_TAP_RAND_SITES=*`), so earlier
//! matches are boot; the census has the state once, so nothing after the start returns to it.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::{clock_ticks, draws};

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
    let (recs, start) = (split_decay(&recs[..cut]), recs[cut].t);
    let mut calls: BTreeMap<String, Vec<[u32; 8]>> = BTreeMap::new();
    for r in draws::outermost(&recs) {
        let ([a, b, c, d], [e, f, g, h]) = (r.s0, r.s1);
        calls.entry(r.site.clone()).or_default().push([a, b, c, d, e, f, g, h]);
    }
    let p = out.join(PINS);
    let pins = json!({ "draws": calls, "boot": true, "clock_ticks": { "shuffle": shuffles(store, start)? } });
    std::fs::write(&p, pins.to_string()).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(p)
}

/// The decks shuffled from `start` on, per number of cards: the OS's randomness, which no census holds.
fn shuffles(store: &Path, start: f64) -> Result<BTreeMap<u64, Vec<Value>>, String> {
    let mut out = BTreeMap::<u64, Vec<Value>>::new();
    for r in clock_ticks::load(&store.join("rand.jsonl").display().to_string())?.iter().filter(|r| r.clock == "shuffle" && r.t >= start) {
        if let Some(cards) = r.ent {
            out.entry(cards).or_default().push(json!({ "tt": r.tt, "rts": r.rts }));
        }
    }
    Ok(out)
}

const DECAY: &str = "DecayEntity.ServerInit";

/// Each decayVariance draw left in the one call ours draws it from. A saved record's (depth 0, or
/// opening a chain of subclass ServerInits) is rsf_server `privilege::decay_load`'s, so those
/// calls start after it; one inside a spawner's call (a tree's hive, a dwelling's crate) is
/// drawn nested in that, so its own row goes. A call left without draws goes too.
fn split_decay(recs: &[draws::Rec]) -> Vec<draws::Rec> {
    let mut out: Vec<Option<draws::Rec>> = recs.iter().cloned().map(Some).collect();
    for (i, r) in recs.iter().enumerate().filter(|(_, r)| r.site == DECAY) {
        let mut depth = r.depth;
        let callers: Vec<usize> = (i + 1..recs.len())
            .take_while(|_| r.depth > 0)
            .filter(|&j| {
                let up = recs[j].depth < depth;
                depth = depth.min(recs[j].depth);
                up
            })
            .take(r.depth as usize)
            .collect();
        if callers.iter().any(|&j| !recs[j].site.ends_with(".ServerInit") || recs[j].s0 != r.s0) {
            out[i] = None;
            continue;
        }
        for j in callers {
            out[j] = Some(draws::Rec { s0: r.s1, ..recs[j].clone() }).filter(|c| c.s0 != c.s1);
        }
    }
    out.into_iter().flatten().collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// det-critters' boot: a water catcher and a hive's tree, each spanning a decay draw.
    #[test]
    fn a_decay_draw_stays_in_one_call() {
        let rec = |site: &str, depth, a: u32, b: u32| draws::Rec { t: 0.0, site: site.into(), depth, s0: [a; 4], s1: [b; 4], ent: None, tag: 0 };
        let recs = [
            rec(DECAY, 0, 1, 2),
            rec(DECAY, 1, 2, 3),
            rec("WaterCatcher.ServerInit", 0, 2, 4),
            rec(DECAY, 2, 5, 6),
            rec("TreeEntity.TryAddTreeAddition", 1, 4, 6),
            rec("TreeEntity.ServerInit", 0, 4, 6),
            rec(DECAY, 1, 6, 7),
            rec("Door.ServerInit", 0, 6, 7),
        ];
        let kept: Vec<_> = split_decay(&recs).iter().map(|r| (r.site.clone(), r.s0[0], r.s1[0])).collect();
        let want = [(DECAY, 1, 2), (DECAY, 2, 3), ("WaterCatcher.ServerInit", 3, 4), ("TreeEntity.TryAddTreeAddition", 4, 6), ("TreeEntity.ServerInit", 4, 6), (DECAY, 6, 7)];
        assert_eq!(kept, want.map(|(s, a, b)| (s.to_owned(), a, b)));
    }
}
