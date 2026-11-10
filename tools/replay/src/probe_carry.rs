//! Boundary carry for records of no player (`user` null: a gun's `ServerTick`, a shell): they
//! follow the shared clock, not an action, but go to the latest action window holding them, and
//! ours dispatches each action a few ms off vanilla's time. A tick between the two dispatch times
//! lands one window early or late on one side: ours +1 in one window, −1 in a later one with only
//! balanced (or no) windows of that key between. Such a pair, the record within `TOL` of the
//! boundaries it crosses, is one call: ours' record moves over.

use std::collections::BTreeMap;

use crate::probes::{Rec, Slot};

/// The largest dispatch offset seen between the two sides (hunt-13: ±0.12 s).
const TOL: f64 = 0.15;

type Key = (String, Option<u64>, Option<u64>);
type Buckets<'a> = BTreeMap<usize, BTreeMap<Key, Vec<&'a Rec>>>;

/// `ids(member, vanilla id)` as `probes::diff` takes it.
pub fn carry(vb: &Buckets, ob: &mut Buckets, slots: &[Slot], ids: &dyn Fn(usize, u64) -> Option<u64>) {
    let mut keys: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
    for (&i, m) in vb.iter().chain(ob.iter()) {
        for k in m.keys().filter(|k| k.1.is_none()) {
            keys.entry(k.clone()).or_default().push(i);
        }
    }
    for (k, mut at) in keys {
        at.sort_by(|&a, &b| slots[a].van.0.total_cmp(&slots[b].van.0).then(a.cmp(&b)));
        at.dedup();
        let surplus = |ob: &Buckets, i: usize| count(ob, i, &k) - count(vb, i, &k);
        let mut x = 0;
        while x < at.len() {
            let Some(y) = (x + 1..at.len()).find(|&y| surplus(ob, at[y]) != 0) else { break };
            let (i, j) = (at[x], at[y]);
            let (di, dj) = (surplus(ob, i), surplus(ob, j));
            // Ours' record and the boundaries it would cross: from the window after `i` to `j`.
            let (first, last) = (slots[at[x + 1]].ours.0, slots[j].ours.0);
            // The moved record must equal the vanilla call it would pair with, else the bucket's
            // extra call is a real one and moving would shift every pair after it.
            let equal = |r: &Rec, at: usize, front: bool| {
                let v = vb.get(&at).and_then(|m| m.get(&k));
                let v = if front { v.and_then(|v| v.first()) } else { v.and_then(|v| v.last()) };
                v.is_some_and(|v| crate::probes::differing(&v.v, &r.v, &|x| ids(slots[at].member, x)).is_empty())
            };
            let moved = if di > 0 && dj < 0 {
                let r = ob.get(&i).and_then(|m| m.get(&k)).and_then(|v| v.last().copied());
                r.filter(|r| last - r.t <= TOL && equal(r, j, true)).map(|r| {
                    ob.get_mut(&i).and_then(|m| m.get_mut(&k)).map(Vec::pop);
                    ob.entry(j).or_default().entry(k.clone()).or_default().insert(0, r);
                })
            } else if di < 0 && dj > 0 {
                let r = ob.get(&j).and_then(|m| m.get(&k)).and_then(|v| v.first().copied());
                r.filter(|r| r.t - first <= TOL && equal(r, i, false)).map(|r| {
                    ob.get_mut(&j).and_then(|m| m.get_mut(&k)).map(|v| v.remove(0));
                    ob.entry(i).or_default().entry(k.clone()).or_default().push(r);
                })
            } else {
                None
            };
            if moved.is_none() || surplus(ob, i) == 0 {
                x += 1;
            }
        }
    }
}

fn count(b: &Buckets, i: usize, k: &Key) -> i64 {
    b.get(&i).and_then(|m| m.get(k)).map_or(0, |v| v.len() as i64)
}
