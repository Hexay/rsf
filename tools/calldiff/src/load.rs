//! A frame's calls ([`super::records`] reads them): call order and each call's probed parent
//! ([`nest`]), and the per-frame rewrites both sides go through before pairing.

use std::collections::{BTreeMap, HashSet};
use std::io::BufRead;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Map, Value};

/// One call. `parent` indexes the same frame's calls (its probed caller).
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub seq: u64,
    pub f: String,
    pub depth: u32,
    pub ent: Option<u64>,
    pub user: Option<u64>,
    pub v: Map<String, Value>,
    pub stack: Vec<String>,
    pub parent: Option<usize>,
    /// Ours' `#[hit]` record whose `ent` is its first `Entity` param, maybe not vanilla's `this`.
    pub loose: bool,
    /// The record carries `pre` (a vector probe's): stepdiff can replay it ([`super::stepdiff`]).
    pub vector: bool,
}

impl Call {
    /// `ent` when it is vanilla's `this` (pairing, comparing).
    pub fn this(&self) -> Option<u64> {
        if self.loose { None } else { self.ent }
    }
}

/// One frame's calls in entry order; `f` = the side's own frame numbers it holds.
#[derive(Debug, Clone, Default)]
pub struct Frame {
    pub f: Vec<u64>,
    pub calls: Vec<Call>,
}

/// Vanilla's `Time.time` per `frameCount`, from SaveClockTap's `frames` runs in the rand.jsonl
/// beside `probe` (a run's first frame's `tt`, then each later frame adds its `dts` entry).
pub fn starts(probe: &Path) -> BTreeMap<u64, f32> {
    #[derive(Deserialize)]
    struct Run {
        clock: Option<String>,
        f: Option<u64>,
        tt: Option<u32>,
        #[serde(default)]
        dts: Vec<u32>,
    }
    let mut out = BTreeMap::new();
    let Ok(file) = std::fs::File::open(probe.with_file_name("rand.jsonl")) else { return out };
    for line in std::io::BufReader::new(file).lines().map_while(Result::ok).filter(|l| l.contains("\"clock\":\"frames")) {
        let Ok(Run { clock: Some(_), f: Some(f), tt: Some(tt), dts }) = serde_json::from_str::<Run>(&line) else { continue };
        let mut t = f32::from_bits(tt);
        out.insert(f, t);
        for (k, d) in dts.iter().enumerate().skip(1) {
            t += f32::from_bits(*d);
            out.insert(f + k as u64, t);
        }
    }
    out
}

/// The vanilla frame (key, sorted `vanilla_keys`) ours' step at `t` folds onto: the latest begun
/// by then. Ours runs its own step grid on vanilla's clock, so several steps can share a frame.
pub fn fold_key(vanilla_keys: &[f32], t: f32) -> Option<f32> {
    let at = vanilla_keys.partition_point(|&s| s <= t);
    at.checked_sub(1).and_then(|i| vanilla_keys.get(i)).copied()
}

/// Ours ports one vanilla method as several fns sharing its tag (`RespawnAt (the damage part)`, a
/// wrapper and its body): a call inside one of the same fn on the same entity is that vanilla
/// call, so it is dropped and its callees move up.
pub fn merge_partials(calls: &mut Vec<Call>) {
    let same = |a: &Call, b: &Call| a.f == b.f && (a.ent == b.ent || a.ent.is_none() || b.ent.is_none());
    let gone: Vec<bool> = (0..calls.len())
        .map(|i| {
            let mut p = calls[i].parent;
            while let Some(j) = p {
                if same(&calls[j], &calls[i]) {
                    return true;
                }
                p = calls[j].parent;
            }
            false
        })
        .collect();
    remove(calls, &gone);
}

/// `--user U`: only calls on U (its `user` or an arg = U, or `ent` one of `ents`: U's entities,
/// [`super::scan`]), their callees and their callers.
pub fn for_user(fr: &mut Frame, u: u64, ents: &HashSet<u64>) {
    // ours' `#[hit]` records carry no `user`: a SteamID arg (`userid`) names it too
    let on = |c: &Call| c.user == Some(u) || c.ent.is_some_and(|e| ents.contains(&e)) || c.v.values().any(|x| x.as_u64() == Some(u));
    let mut keep = vec![false; fr.calls.len()];
    // entry order: a caller precedes its callees
    for i in 0..fr.calls.len() {
        if on(&fr.calls[i]) || fr.calls[i].parent.is_some_and(|p| keep[p] && on_path(&fr.calls, p, &on)) {
            keep[i] = true;
            let mut at = fr.calls[i].parent;
            while let Some(j) = at {
                keep[j] = true;
                at = fr.calls[j].parent;
            }
        }
    }
    let gone: Vec<bool> = keep.iter().map(|k| !k).collect();
    remove(&mut fr.calls, &gone);
}

/// Whether `calls[i]` or a caller of it is on the user.
fn on_path(calls: &[Call], i: usize, on: &dyn Fn(&Call) -> bool) -> bool {
    let mut at = Some(i);
    while let Some(j) = at {
        if on(&calls[j]) {
            return true;
        }
        at = calls[j].parent;
    }
    false
}

/// Drops the `gone` calls (nested already); their callees move up to the nearest kept caller.
pub fn remove(calls: &mut Vec<Call>, gone: &[bool]) {
    if !gone.contains(&true) {
        return;
    }
    let depth: Vec<u32> = (0..calls.len())
        .map(|i| {
            let mut d = 0;
            let mut p = calls[i].parent;
            while let Some(j) = p {
                d += u32::from(!gone[j]);
                p = calls[j].parent;
            }
            d
        })
        .collect();
    let mut k = 0;
    calls.retain(|_| {
        k += 1;
        !gone[k - 1]
    });
    let kept: Vec<u32> = depth.iter().zip(gone.iter()).filter(|(_, g)| !**g).map(|(d, _)| *d).collect();
    calls.iter_mut().zip(kept).for_each(|(c, d)| c.depth = d);
    nest(calls);
}

/// Entry order, and each call's parent: the latest earlier call at the nearest level up (levels
/// whose records were dropped are skipped).
pub fn nest(calls: &mut [Call]) {
    calls.sort_by_key(|c| c.seq);
    let mut open: Vec<Option<usize>> = Vec::new();
    for (i, c) in calls.iter_mut().enumerate() {
        let d = c.depth as usize;
        open.resize(d, None);
        c.parent = open.iter().rev().find_map(|x| *x);
        open.push(Some(i));
    }
}

/// The probed callers of `calls[i]`, innermost first.
pub fn path(calls: &[Call], i: usize) -> Vec<&Call> {
    let mut out = Vec::new();
    let mut at = calls[i].parent;
    while let Some(p) = at {
        out.push(&calls[p]);
        at = calls[p].parent;
    }
    out
}
