//! Fns whose calls part in most frames that make them: ours calls a tagged fn on another path,
//! another dispatch level (`BaseNetworkable.Save` vs `WorldItem.Save`), or with a per-frame arg
//! that never matches. Their first difference names nothing new each frame, so they are listed
//! and left out of the first-divergence pick (`--all` keeps them), as are fns ours never calls
//! though vanilla does repeatedly. A one-off missing call (a step ours skips once) stays in.

use std::collections::{HashMap, HashSet};

use super::align::Paired;

/// Frames parting at least this often, and in at least half the frames calling the fn.
const MIN_FRAMES: usize = 10;

#[derive(Debug, Clone, Default)]
pub struct Row {
    pub f: String,
    pub vanilla: usize,
    pub ours: usize,
    /// Frames either side calls it in, and of those the ones where counts or a pair differ.
    pub frames: usize,
    pub parting: usize,
    /// Frames vanilla calls it in.
    pub vframes: usize,
}

/// Every fn's row, worst first; the structural ones are `is(row)`.
pub fn rows(frames: &[Paired]) -> Vec<Row> {
    let mut m: HashMap<&str, Row> = HashMap::new();
    for p in frames {
        let mut here: HashMap<&str, (usize, usize, bool)> = HashMap::new();
        p.v.calls.iter().for_each(|c| here.entry(&c.f).or_default().0 += 1);
        p.o.calls.iter().for_each(|c| here.entry(&c.f).or_default().1 += 1);
        for (v, _, fields) in &p.pairs {
            if !fields.is_empty() {
                here.entry(&p.v.calls[*v].f).or_default().2 = true;
            }
        }
        for (f, (v, o, uneq)) in here {
            let r = m.entry(f).or_insert_with(|| Row { f: f.to_owned(), ..Row::default() });
            r.vanilla += v;
            r.ours += o;
            r.frames += 1;
            r.vframes += usize::from(v > 0);
            r.parting += usize::from(v != o || uneq);
        }
    }
    let mut out: Vec<Row> = m.into_values().collect();
    out.sort_by(|a, b| b.parting.cmp(&a.parting).then(a.f.cmp(&b.f)));
    out
}

pub fn is(r: &Row) -> bool {
    r.parting >= MIN_FRAMES && r.parting * 2 >= r.frames
}

/// Vanilla calls it and ours never does in the whole window: ours does that work inline or under
/// another tag (a coverage gap, `porttags`), so its calls name no divergence. A fn ours does call,
/// just not where vanilla did, stays a candidate.
pub fn unreached(r: &Row) -> bool {
    r.ours == 0 && r.vanilla > 0
}

/// What the first-divergence pick leaves out.
#[derive(Debug, Default)]
pub struct Skip {
    pub fns: HashSet<String>,
    /// Fns vanilla calls in ≥ 90 % of frames (`ServerMgr.Update`, a per-frame tick): ours' step
    /// grid runs them once per step, several steps to a vanilla frame or none, so only their
    /// pairs' values count, not missing or extra calls.
    pub cadence: HashSet<String>,
    /// [`unreached`].
    pub unreached: HashSet<String>,
    /// [`strays`].
    pub strays: HashSet<(String, u64)>,
}

/// Ours' (fn, ent) called in ≥ 3 frames on an entity vanilla never calls the fn on: a hit before
/// the type check (`save_world_item` for every entity), not a divergence; listed to fix the tag.
pub fn strays(frames: &[Paired], ids: &dyn Fn(u64) -> Option<u64>) -> HashSet<(String, u64)> {
    let mut vanilla: HashSet<(&str, u64)> = HashSet::new();
    let mut ours: HashMap<(&str, u64), usize> = HashMap::new();
    for p in frames {
        p.v.calls.iter().filter_map(|c| Some((c.f.as_str(), c.ent.and_then(ids)?))).for_each(|k| _ = vanilla.insert(k));
        let here: HashSet<(&str, u64)> = p.o.calls.iter().filter_map(|c| Some((c.f.as_str(), c.ent?))).collect();
        here.into_iter().for_each(|k| *ours.entry(k).or_default() += 1);
    }
    let called: HashSet<&str> = vanilla.iter().map(|k| k.0).collect();
    ours.into_iter().filter(|(k, n)| *n >= 3 && called.contains(k.0) && !vanilla.contains(k)).map(|((f, e), _)| (f.to_owned(), e)).collect()
}

impl Skip {
    pub fn leaves_out(&self, f: &str) -> bool {
        self.fns.contains(f) || self.unreached.contains(f)
    }
}

pub fn skip(rows: &[Row], r: &super::align::Aligned, all: bool) -> Skip {
    if all {
        return Skip::default();
    }
    let frames = r.frames.len();
    Skip {
        fns: rows.iter().filter(|r| is(r)).map(|r| r.f.clone()).collect(),
        unreached: rows.iter().filter(|r| unreached(r)).map(|r| r.f.clone()).collect(),
        cadence: rows.iter().filter(|r| r.vframes * 10 >= frames * 9).map(|r| r.f.clone()).collect(),
        strays: r.strays.clone(),
    }
}
