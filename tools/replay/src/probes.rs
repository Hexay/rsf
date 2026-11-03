//! Function probes (docs/net/PROBES.md): vanilla's `probe.jsonl` against ours, each record put in
//! the replayed action whose window holds it, then paired per (fn, user, ent) in call order.
//! Report text and wiring: `probe_report.rs`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
pub struct Rec {
    pub t: f64,
    pub seq: u64,
    #[serde(rename = "fn")]
    pub f: String,
    pub ent: Option<u64>,
    pub user: Option<u64>,
    #[serde(default)]
    pub v: BTreeMap<String, Value>,
}

/// In call order (`seq`).
pub fn load(path: &Path) -> Result<Vec<Rec>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut recs = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| serde_json::from_str::<Rec>(l).map_err(|e| format!("{}:{}: {e}", path.display(), i + 1)))
        .collect::<Result<Vec<_>, _>>()?;
    recs.sort_by_key(|r| r.seq);
    Ok(recs)
}

/// A replayed action: whose, and its window on each side (unix seconds, end exclusive).
#[derive(Debug, Clone, Copy)]
pub struct Slot {
    pub member: usize,
    pub n: usize,
    pub user: u64,
    pub van: (f64, f64),
    pub ours: (f64, f64),
}

#[derive(Debug, Serialize)]
pub struct Unequal {
    pub f: String,
    /// Vanilla's.
    pub ent: Option<u64>,
    pub user: Option<u64>,
    pub field: String,
    pub vanilla: Value,
    pub ours: Value,
    /// Every field that differs.
    pub fields: Vec<String>,
    pub seq: (u64, u64),
}

#[derive(Debug, Default, Serialize)]
pub struct Totals {
    pub paired: usize,
    pub unequal: usize,
    pub unpaired_vanilla: usize,
    pub unpaired_ours: usize,
    /// Records in no replayed action's window (before the window, between distant actions, or
    /// another player's).
    pub outside_vanilla: usize,
    pub outside_ours: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct Diff {
    pub totals: Totals,
    /// Slot index → its first unequal pair (by vanilla's call order).
    pub first: BTreeMap<usize, Unequal>,
}

/// The slot of `r` (window `w` of a slot): the latest-starting window holding `r.t` of a member
/// whose player it is; a record with no player may belong to any member.
fn slot_of(slots: &[Slot], r: &Rec, w: fn(&Slot) -> (f64, f64)) -> Option<usize> {
    slots
        .iter()
        .enumerate()
        .filter(|(_, s)| r.user.is_none_or(|u| u == s.user))
        .filter(|(_, s)| (w(s).0..w(s).1).contains(&r.t))
        .max_by(|a, b| w(a.1).0.total_cmp(&w(b.1).0))
        .map(|(i, _)| i)
}

type Key = (String, Option<u64>, Option<u64>);
type Buckets<'a> = BTreeMap<usize, BTreeMap<Key, Vec<&'a Rec>>>;

/// `ids(member, vanilla id)`: ours for vanilla's net id, as that member's replay mapped it.
pub fn diff(van: &[Rec], ours: &[Rec], slots: &[Slot], ids: &dyn Fn(usize, u64) -> Option<u64>) -> Diff {
    let mut d = Diff::default();
    let mut vb: Buckets = BTreeMap::new();
    let mut ob: Buckets = BTreeMap::new();
    for r in van {
        match slot_of(slots, r, |s| s.van) {
            Some(i) => {
                let ent = r.ent.map(|e| ids(slots[i].member, e).unwrap_or(e));
                vb.entry(i).or_default().entry((r.f.clone(), r.user, ent)).or_default().push(r);
            }
            None => d.totals.outside_vanilla += 1,
        }
    }
    for r in ours {
        match slot_of(slots, r, |s| s.ours) {
            Some(i) => ob.entry(i).or_default().entry((r.f.clone(), r.user, r.ent)).or_default().push(r),
            None => d.totals.outside_ours += 1,
        }
    }
    let empty = BTreeMap::new();
    for (i, slot) in slots.iter().enumerate() {
        let (v, o) = (vb.get(&i).unwrap_or(&empty), ob.get(&i).unwrap_or(&empty));
        let id = |x: u64| ids(slot.member, x);
        for (k, vs) in v {
            let os = o.get(k).map_or(&[][..], Vec::as_slice);
            pair(&mut d, i, vs, os, &id);
        }
        d.totals.unpaired_ours += o.iter().filter(|(k, _)| !v.contains_key(*k)).map(|(_, os)| os.len()).sum::<usize>();
    }
    d
}

fn pair(d: &mut Diff, slot: usize, vs: &[&Rec], os: &[&Rec], id: &dyn Fn(u64) -> Option<u64>) {
    let n = vs.len().min(os.len());
    d.totals.paired += n;
    d.totals.unpaired_vanilla += vs.len() - n;
    d.totals.unpaired_ours += os.len() - n;
    for (a, b) in vs.iter().zip(os) {
        let fields = differing(&a.v, &b.v, id);
        let Some(field) = fields.first().cloned() else { continue };
        d.totals.unequal += 1;
        if d.first.get(&slot).is_some_and(|u| u.seq.0 < a.seq) {
            continue;
        }
        let get = |m: &BTreeMap<String, Value>| m.get(&field).cloned().unwrap_or_else(|| Value::String("<absent>".into()));
        d.first.insert(
            slot,
            Unequal { f: a.f.clone(), ent: a.ent, user: a.user, vanilla: get(&a.v), ours: get(&b.v), field, fields, seq: (a.seq, b.seq) },
        );
    }
}

/// Fields whose values differ, inputs before `ret`.
fn differing(a: &BTreeMap<String, Value>, b: &BTreeMap<String, Value>, id: &dyn Fn(u64) -> Option<u64>) -> Vec<String> {
    let mut keys: Vec<&String> = a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))).collect();
    keys.sort_by_key(|k| (k.as_str() == "ret", k.as_str()));
    keys.into_iter()
        .filter(|k| match (a.get(*k), b.get(*k)) {
            (Some(x), Some(y)) => !same(x, y, id),
            _ => true,
        })
        .cloned()
        .collect()
}

/// Identical, or a number that is vanilla's net id for ours' (an entity-valued field).
pub fn same(a: &Value, b: &Value, id: &dyn Fn(u64) -> Option<u64>) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x == y || x.as_u64().and_then(id).is_some_and(|o| Some(o) == y.as_u64()),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q, id)),
        _ => a == b,
    }
}

#[cfg(test)]
#[path = "probes_tests.rs"]
mod tests;
