//! Re-split for records of no player (`user` null: a gun's `ServerTick`, its clamps): between two
//! windows where both sides have made the same number of a key's calls, ours' run of calls equal
//! to vanilla's, call by call, is the same calls cut at other action boundaries. Ours stamps a
//! frame's calls at its start (frame grid), vanilla mid-frame on the wall clock, so a tick moves a
//! window early with every call after it in that window (inv5-weaponmod-s30: ClampYaw from the
//! rider's input paired with the tick's). Such a run takes vanilla's cut when every pair is equal
//! and its two stamps, each from its window's start, are within one frame plus `STAMP_OFFSET`
//! (frame-start vs mid-frame, the action's dispatch on a frame); otherwise the run stays as it is.
//! `probe_carry` moves single boundary calls first.

use std::collections::BTreeMap;
use std::path::Path;

use crate::probes::{Rec, Slot};

/// Ours − vanilla on the window clock beyond the frame step: measured ≤ 0.025 s on
/// inv5-weaponmod-s30, build2-portal, deaths-npchits-s14 (sequence-equal ownerless calls).
const STAMP_OFFSET: f64 = 0.03;

/// The longest step either side's stamps sit on: vanilla's longest recorded frame (`pins.json`
/// `clock_ticks.frames`, f32 `deltaTime` bits), else the free clock's 1/240 s.
pub fn longest_frame(pins: &Path) -> f64 {
    let v: Option<serde_json::Value> = std::fs::read_to_string(pins).ok().and_then(|t| serde_json::from_str(&t).ok());
    let frames = v.as_ref().and_then(|v| v["clock_ticks"]["frames"].as_array()).cloned().unwrap_or_default();
    // the pre-roll's frames (`frames_pre`: before the window's save) are no window step
    let pre = v.as_ref().and_then(|v| v["clock_ticks"]["frames_pre"].as_u64()).unwrap_or(0) as usize;
    frames.iter().skip(pre).filter_map(|b| b.as_u64()).map(|b| f64::from(f32::from_bits(b as u32))).fold(1.0 / 240.0, f64::max)
}

type Key = (String, Option<u64>, Option<u64>);
type Buckets<'a> = BTreeMap<usize, BTreeMap<Key, Vec<&'a Rec>>>;

/// `ids(member, vanilla id)` as `probes::diff` takes it.
pub fn resplit<'a>(vb: &Buckets<'a>, ob: &mut Buckets<'a>, slots: &[Slot], ids: &dyn Fn(usize, u64) -> Option<u64>, frame: f64) {
    let mut keys: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
    for (&i, m) in vb.iter().chain(ob.iter()) {
        for k in m.keys().filter(|k| k.1.is_none()) {
            keys.entry(k.clone()).or_default().push(i);
        }
    }
    for (k, mut at) in keys {
        at.sort_by(|&a, &b| slots[a].van.0.total_cmp(&slots[b].van.0).then(a.cmp(&b)));
        at.dedup();
        let (mut start, mut balance) = (0, 0i64);
        for (x, &i) in at.iter().enumerate() {
            balance += len(ob, i, &k) - len(vb, i, &k);
            if balance == 0 {
                if x > start {
                    apply(vb, ob, slots, ids, frame + STAMP_OFFSET, &k, &at[start..=x]);
                }
                start = x + 1;
            }
        }
    }
}

/// One balanced run of windows `run`: ours re-cut to vanilla's counts when every call is equal.
fn apply<'a>(vb: &Buckets<'a>, ob: &mut Buckets<'a>, slots: &[Slot], ids: &dyn Fn(usize, u64) -> Option<u64>, tol: f64, k: &Key, run: &[usize]) {
    fn get<'a>(b: &Buckets<'a>, i: usize, k: &Key) -> Vec<&'a Rec> {
        b.get(&i).and_then(|m| m.get(k)).cloned().unwrap_or_default()
    }
    let ours: Vec<&Rec> = run.iter().flat_map(|&i| get(ob, i, k)).collect();
    let mut cut: Vec<(usize, Vec<&Rec>)> = Vec::new();
    let mut n = 0;
    for &i in run {
        let v = get(vb, i, k);
        let o = &ours[n..n + v.len()];
        let fits = v.iter().zip(o).all(|(a, b)| {
            let near = ((b.t - slots[i].ours.0) - (a.t - slots[i].van.0)).abs() <= tol;
            near && crate::probes::differing(&a.v, &b.v, &|x| ids(slots[i].member, x)).is_empty()
        });
        if !fits {
            return;
        }
        cut.push((i, o.to_vec()));
        n += v.len();
    }
    for (i, o) in cut {
        let m = ob.entry(i).or_default();
        if o.is_empty() {
            m.remove(k);
        } else {
            m.insert(k.clone(), o);
        }
    }
}

fn len(b: &Buckets, i: usize, k: &Key) -> i64 {
    b.get(&i).and_then(|m| m.get(k)).map_or(0, |v| v.len() as i64)
}
