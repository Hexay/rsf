//! Both sides' call records, grouped into vanilla's frames: vanilla's `probe.jsonl` with the
//! `frame = true` stamps (`f`, `tt`), ours' `trace.jsonl` (`f`, `vt` = vanilla's `Time.time` of
//! the frame ours handles). Records are written at exit; `seq` (taken at entry) restores the
//! call order and `depth` each call's probed parent.

use std::collections::{BTreeMap, HashSet};
use std::io::BufRead;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Deserialize)]
struct Line {
    seq: Option<u64>,
    #[serde(rename = "fn")]
    f: String,
    depth: Option<u32>,
    #[serde(rename = "f")]
    frame: Option<u64>,
    tt: Option<u32>,
    vt: Option<u32>,
    ent: Option<Value>,
    user: Option<u64>,
    #[serde(default)]
    v: Map<String, Value>,
    stack: Option<Vec<String>>,
    #[serde(default)]
    capped: bool,
    #[serde(default)]
    skip: bool,
    #[serde(default)]
    loose: bool,
}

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

#[derive(Debug, Default)]
pub struct Side {
    /// Keyed by vanilla's `Time.time` bits of the frame.
    pub frames: BTreeMap<u32, Frame>,
    pub fns: HashSet<String>,
    /// Records without a frame stamp (vanilla: not `frame = true`; ours: outside the window).
    pub unstamped: usize,
    pub capped: usize,
}

pub enum Which {
    Vanilla,
    Ours,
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

/// Ours' frames (keyed by `vt`) onto vanilla's: each to the latest vanilla frame begun by then.
/// Ours runs its own step grid on vanilla's clock, so several steps can share a vanilla frame.
pub fn fold(ours: Side, vanilla_keys: &[f32]) -> Side {
    let mut out = Side { fns: ours.fns, unstamped: ours.unstamped, capped: ours.capped, frames: BTreeMap::new() };
    for (k, fr) in ours.frames {
        let t = f32::from_bits(k);
        let at = vanilla_keys.partition_point(|&s| s <= t);
        let Some(&s) = at.checked_sub(1).and_then(|i| vanilla_keys.get(i)) else {
            out.unstamped += fr.calls.len();
            continue;
        };
        let e = out.frames.entry(s.to_bits()).or_default();
        e.f.extend(fr.f);
        e.calls.extend(fr.calls);
    }
    out.frames.values_mut().for_each(|fr| {
        nest(&mut fr.calls);
        merge_partials(&mut fr.calls);
    });
    out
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

/// `--user U`: only calls on U (its `user` or an arg = U, or `ent` = an entity U's calls name),
/// their callees and their callers. `known`: U's entities from the other side (ours' `#[hit]`
/// records carry no `user`, so ours takes vanilla's, mapped). Returns the entities used.
pub fn for_user(side: &mut Side, u: u64, known: &HashSet<u64>) -> HashSet<u64> {
    let mut ents: HashSet<u64> = side.frames.values().flat_map(|fr| &fr.calls).filter(|c| c.user == Some(u)).filter_map(|c| c.ent).collect();
    ents.extend(known);
    // ours' `#[hit]` records carry no `user`: a SteamID arg (`userid`) names it too
    let on = |c: &Call| c.user == Some(u) || c.ent.is_some_and(|e| ents.contains(&e)) || c.v.values().any(|x| x.as_u64() == Some(u));
    for fr in side.frames.values_mut() {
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
    ents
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

/// `starts`: vanilla's frame `Time.time`s ([`starts`]); a frame without one keys by its records' latest `tt`.
/// `keep`: only these fns' calls are kept (`side.fns` still lists every fn seen), so a large
/// capture's calls ours never armed cost no memory.
pub fn load(path: &Path, which: Which, starts: &BTreeMap<u64, f32>, keep: Option<&HashSet<String>>) -> Result<Side, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut side = Side::default();
    // vanilla: frameCount → (max tt, calls); FixedUpdate calls see fixedTime, Update's is the latest
    let mut by_frame: BTreeMap<u64, (u32, Vec<Call>)> = BTreeMap::new();
    for (n, line) in std::io::BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|e| format!("{}: {e}", path.display()))?;
        if line.is_empty() {
            continue;
        }
        let r: Line = serde_json::from_str(&line).map_err(|e| format!("{}:{}: {e}", path.display(), n + 1))?;
        if r.capped {
            side.capped += 1;
            continue;
        }
        let (Some(seq), Some(depth)) = (r.seq, r.depth) else { continue };
        if r.skip {
            continue;
        }
        let stamp = match which {
            Which::Vanilla => r.frame.zip(r.tt),
            Which::Ours => r.frame.zip(r.vt),
        };
        let Some((frame, tt)) = stamp else {
            side.unstamped += 1;
            continue;
        };
        if !side.fns.contains(&r.f) {
            side.fns.insert(r.f.clone());
        }
        if keep.is_some_and(|k| !k.contains(&r.f)) {
            continue;
        }
        let call = Call { seq, f: r.f, depth, ent: r.ent.as_ref().and_then(Value::as_u64), user: r.user, v: r.v, stack: r.stack.unwrap_or_default(), parent: None, loose: r.loose };
        let e = by_frame.entry(frame).or_insert((tt, Vec::new()));
        if f32::from_bits(tt) > f32::from_bits(e.0) {
            e.0 = tt;
        }
        e.1.push(call);
    }
    for (f, (tt, calls)) in by_frame {
        let key = match which {
            Which::Vanilla => starts.get(&f).map_or(tt, |s| s.to_bits()),
            Which::Ours => tt,
        };
        let fr = side.frames.entry(key).or_default();
        fr.f.push(f);
        fr.calls.extend(calls);
    }
    // vanilla too: an overload calling its sibling (CanInteract(), CanInteract(bool)) is one call
    side.frames.values_mut().for_each(|fr| {
        nest(&mut fr.calls);
        merge_partials(&mut fr.calls);
    });
    Ok(side)
}

/// Entry order, and each call's parent: the latest earlier call at the nearest level up (levels
/// whose records [`load`] dropped are skipped).
pub fn nest(calls: &mut [Call]) {
    calls.sort_by_key(|c| c.seq);
    let mut open: Vec<Option<usize>> = Vec::new();
    for i in 0..calls.len() {
        let d = calls[i].depth as usize;
        open.resize(d, None);
        calls[i].parent = open.iter().rev().find_map(|x| *x);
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

/// `trace.fns.json`'s armed fns beside ours' trace, else `None`.
pub fn armed(trace: &Path) -> Option<HashSet<String>> {
    #[derive(Deserialize)]
    struct F {
        armed: Vec<String>,
    }
    let s = std::fs::read_to_string(trace.with_file_name("trace.fns.json")).ok()?;
    serde_json::from_str::<F>(&s).ok().map(|f| f.armed.into_iter().collect())
}
