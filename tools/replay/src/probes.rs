//! Function probes (docs/net/PROBES.md): vanilla's `probe.jsonl` against ours, each record put in
//! the replayed action whose window holds it, then paired per (fn, user, ent) in call order — per
//! fn alone for a fn ours records `loose`. Report text and wiring: `probe_report.rs`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::probe_fields::Fields;

#[derive(Debug, Clone, Deserialize)]
pub struct Rec {
    /// Absent only on a vector probe's `skip` record ([`load`] drops those).
    #[serde(default)]
    pub t: f64,
    pub seq: u64,
    #[serde(rename = "fn")]
    pub f: String,
    #[serde(default)]
    pub ent: Option<u64>,
    #[serde(default)]
    pub user: Option<u64>,
    #[serde(default)]
    pub v: Fields,
    /// Probed callers on the stack.
    #[serde(default)]
    pub depth: u32,
    /// Ours: the call site could not tell ent/user.
    #[serde(default)]
    pub loose: bool,
    /// Vanilla: a cap marker — `f` records nothing for the rest of this wall second.
    #[serde(default)]
    pub capped: bool,
    /// Vanilla: a vector probe's call over its cap or turned down by `when`, kept only so the
    /// vector extract's nesting holds; not a recorded call (docs/net/PROBES.md § Vectors).
    #[serde(default)]
    pub skip: bool,
    /// The end of a cap's wall second (moved with `t` by a warp).
    #[serde(skip)]
    pub cap_end: f64,
    /// Vanilla, vector probes: the state before the call.
    #[serde(default)]
    pub pre: Option<Pre>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pre {
    /// `[Time.time, Time.realtimeSinceStartup, Time.frameCount]`, the floats as bits.
    #[serde(default)]
    pub clk: Vec<Value>,
    #[serde(default)]
    pub nodes: Vec<Node>,
}

/// A recorded object, of whose fields only a work queue's are kept (`probe_stage_queue`).
#[derive(Debug, Clone, Deserialize)]
pub struct Node {
    #[serde(default)]
    pub v: Option<QueueAt>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QueueAt {
    #[serde(default, rename = "currentIndex")]
    pub index: Value,
    #[serde(default, rename = "powergridEntities.Count")]
    pub grid_entities: Value,
}

impl Rec {
    /// The call's `Time.time`, when its probe recorded it.
    pub fn game_time(&self) -> Option<f32> {
        f32_of(self.pre.as_ref()?.clk.first()?)
    }
}

/// A probe float (`"0x…"` f32 bits).
pub fn f32_of(v: &Value) -> Option<f32> {
    u32::from_str_radix(v.as_str()?.strip_prefix("0x")?, 16).ok().map(f32::from_bits)
}

/// Each player's net id → its userid: the `user` most of its `BasePlayer.*` records carry. Gotcha:
/// `user` is the first BasePlayer param's when there is one (`ShouldNetworkTo(player)`), so a
/// player's records also name the others.
pub fn player_users(recs: &[Rec]) -> HashMap<u64, u64> {
    let mut counts: HashMap<u64, HashMap<u64, usize>> = HashMap::new();
    for r in recs.iter().filter(|r| r.f.starts_with("BasePlayer.")) {
        if let (Some(ent), Some(user)) = (r.ent, r.user) {
            *counts.entry(ent).or_default().entry(user).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .filter_map(|(ent, c)| c.into_iter().max_by_key(|&(u, n)| (n, u)).map(|(u, _)| (ent, u)))
        .collect()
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
    recs.retain(|r| !r.skip);
    recs.sort_by_key(|r| r.seq);
    recs.iter_mut().for_each(|r| r.cap_end = r.t.floor() + 1.0);
    Ok(recs)
}

/// The fns ours can record: its `probe.fns.json` beside the records (the `#[port]` ones) plus
/// every fn it did record (hand-written sites); `None` without the file.
pub fn instrumented(ours: &Path, recs: &[Rec]) -> Option<HashSet<String>> {
    #[derive(Deserialize)]
    struct F {
        fns: HashSet<String>,
    }
    let text = std::fs::read_to_string(ours.with_file_name("probe.fns.json")).ok()?;
    let mut fns = serde_json::from_str::<F>(&text).ok()?.fns;
    fns.extend(recs.iter().map(|r| r.f.clone()));
    Some(fns)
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

/// A slot's first differing call: an unequal pair, or a call only one side made.
#[derive(Debug, Clone, Serialize)]
pub struct Unequal {
    pub f: String,
    /// `unequal`, `vanilla only` or `ours only`.
    pub kind: &'static str,
    /// Vanilla's (ours' for `ours only`).
    pub ent: Option<u64>,
    pub user: Option<u64>,
    /// `-` for a one-sided call; its values are the side's whole `v`.
    pub field: String,
    pub vanilla: Value,
    pub ours: Value,
    /// Every field that differs.
    pub fields: Vec<String>,
    pub seq: (Option<u64>, Option<u64>),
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
    /// Vanilla records of fns ours has no probe at (not in its probe.fns.json).
    pub unprobed_vanilla: usize,
    /// Records left out of slots where vanilla capped their fn.
    pub capped: usize,
    /// Vanilla records on entities ours cannot have (`Scope::unseen`); still compared.
    pub unseen_vanilla: usize,
    /// Per probe site: `[unequal, unpaired vanilla, unpaired ours]`.
    pub by_fn: BTreeMap<String, [usize; 3]>,
}

#[derive(Debug, Default, Serialize)]
pub struct Diff {
    pub totals: Totals,
    /// Slot index → its first differing call (vanilla's call order, then ours').
    pub first: BTreeMap<usize, Unequal>,
}

/// The slot of `r` (window `w` of a slot): the latest-starting window holding `r.t` of a member
/// whose player it is; a record with no player may belong to any member. Ours' windows of
/// actions it ran in one frame start together: the later vanilla action wins, as on vanilla's side.
fn slot_of(slots: &[Slot], r: &Rec, w: fn(&Slot) -> (f64, f64)) -> Option<usize> {
    slots
        .iter()
        .enumerate()
        .filter(|(_, s)| r.user.is_none_or(|u| u == s.user))
        .filter(|(_, s)| (w(s).0..w(s).1).contains(&r.t))
        .max_by(|a, b| w(a.1).0.total_cmp(&w(b.1).0).then(a.1.van.0.total_cmp(&b.1.van.0)))
        .map(|(i, _)| i)
}

type Key = (String, Option<u64>, Option<u64>);
type Buckets<'a> = BTreeMap<usize, BTreeMap<Key, Vec<&'a Rec>>>;

/// What the two streams have to agree on: `instrumented` (ours' probe.fns.json) drops vanilla
/// records ours cannot make; vanilla's cap markers drop their fn from the slots they overlap.
pub struct Scope<'a> {
    pub instrumented: Option<&'a HashSet<String>>,
    /// Vanilla net ids no replayed client saw and ours never spawns: their records stay unpaired,
    /// and an action whose first differing call is one gets the `UNSEEN` kind (its own cause).
    pub unseen: Option<&'a HashSet<u64>>,
    /// `probe_resplit::longest_frame`.
    pub frame: f64,
}

/// `Unequal::kind` (and triage cause) of a vanilla-only call on a `Scope::unseen` entity.
pub const UNSEEN: &str = "unseen animal fight";

fn is_unseen(scope: &Scope, ent: Option<u64>) -> bool {
    ent.is_some_and(|e| scope.unseen.is_some_and(|u| u.contains(&e)))
}

/// `ids(member, vanilla id)`: ours for vanilla's net id, as that member's replay mapped it.
pub fn diff(van: &[Rec], ours: &[Rec], slots: &[Slot], ids: &dyn Fn(usize, u64) -> Option<u64>, scope: &Scope) -> Diff {
    let mut d = Diff::default();
    let loose: HashSet<&str> = ours.iter().filter(|r| r.loose).map(|r| r.f.as_str()).collect();
    let van_fns: HashSet<&str> = van.iter().map(|r| r.f.as_str()).collect();
    let caps: Vec<(&str, f64, f64)> = van.iter().filter(|r| r.capped).map(|r| (r.f.as_str(), r.t, r.cap_end)).collect();
    let capped = |i: usize, f: &str| caps.iter().any(|&(c, a, b)| c == f && a < slots[i].van.1 && slots[i].van.0 < b);
    let key = |r: &Rec, ent: Option<u64>| if loose.contains(r.f.as_str()) { (r.f.clone(), None, None) } else { (r.f.clone(), r.user, ent) };
    let mut vb: Buckets = BTreeMap::new();
    let mut ob: Buckets = BTreeMap::new();
    for r in van.iter().filter(|r| !r.capped) {
        if scope.instrumented.is_some_and(|s| !s.contains(&r.f)) {
            d.totals.unprobed_vanilla += 1;
            continue;
        }
        d.totals.unseen_vanilla += usize::from(is_unseen(scope, r.ent));
        match slot_of(slots, r, |s| s.van) {
            Some(i) if capped(i, &r.f) => d.totals.capped += 1,
            Some(i) => {
                let ent = r.ent.map(|e| ids(slots[i].member, e).unwrap_or(e));
                vb.entry(i).or_default().entry(key(r, ent)).or_default().push(r);
            }
            None => d.totals.outside_vanilla += 1,
        }
    }
    for r in ours {
        match slot_of(slots, r, |s| s.ours) {
            Some(i) if capped(i, &r.f) => d.totals.capped += 1,
            Some(i) => ob.entry(i).or_default().entry(key(r, r.ent)).or_default().push(r),
            None => d.totals.outside_ours += 1,
        }
    }
    crate::probe_carry::carry(&vb, &mut ob, slots, ids);
    crate::probe_resplit::resplit(&vb, &mut ob, slots, ids, scope.frame);
    let empty = BTreeMap::new();
    for (i, slot) in slots.iter().enumerate() {
        let (v, o) = (vb.get(&i).unwrap_or(&empty), ob.get(&i).unwrap_or(&empty));
        let id = |x: u64| ids(slot.member, x);
        let keys: BTreeSet<&Key> = v.keys().chain(o.keys()).collect();
        let mut found = Vec::new();
        for k in keys {
            let vs = v.get(k).map_or(&[][..], Vec::as_slice);
            let os = o.get(k).map_or(&[][..], Vec::as_slice);
            // A fn vanilla never recorded may be one its tap could not patch (or one the JIT inlined).
            found.extend(pair(&mut d.totals, vs, os, &id).filter(|u| u.kind != "ours only" || van_fns.contains(u.f.as_str())));
        }
        // The member's own calls first (a gun or shell no one owns ticks in every window and
        // would name every action), then vanilla's call order; a call only ours made ranks after
        // every vanilla one.
        let others = |u: &Unequal| u.user != Some(slot.user);
        if let Some(mut u) = found.into_iter().min_by_key(|u| (others(u), u.seq.0.is_none(), u.seq.0, u.seq.1)) {
            if u.kind == "vanilla only" && is_unseen(scope, u.ent) {
                u.kind = UNSEEN;
            }
            d.first.insert(i, u);
        }
    }
    d
}

/// Pairs one key's records in call order; the first differing call of them, if any.
fn pair(t: &mut Totals, vs: &[&Rec], os: &[&Rec], id: &dyn Fn(u64) -> Option<u64>) -> Option<Unequal> {
    let n = vs.len().min(os.len());
    t.paired += n;
    t.unpaired_vanilla += vs.len() - n;
    t.unpaired_ours += os.len() - n;
    if let Some(f) = vs.first().or(os.first()).map(|r| &r.f) && vs.len() != os.len() {
        let site = t.by_fn.entry(f.clone()).or_default();
        site[1] += vs.len() - n;
        site[2] += os.len() - n;
    }
    let mut first = None;
    for (a, b) in vs.iter().zip(os) {
        let fields = differing(&a.v, &b.v, id);
        let Some(field) = fields.first().cloned() else { continue };
        t.unequal += 1;
        t.by_fn.entry(a.f.clone()).or_default()[0] += 1;
        if first.is_none() {
            let get = |m: &Fields| m.get(&field).cloned().unwrap_or(Value::Null);
            first = Some(Unequal {
                f: a.f.clone(),
                kind: "unequal",
                ent: a.ent,
                user: a.user,
                vanilla: get(&a.v),
                ours: get(&b.v),
                field,
                fields,
                seq: (Some(a.seq), Some(b.seq)),
            });
        }
    }
    let whole = |r: &Rec| serde_json::to_value(&r.v).unwrap_or_default();
    let one_sided = |r: &Rec, vanilla: bool| Unequal {
        f: r.f.clone(),
        kind: if vanilla { "vanilla only" } else { "ours only" },
        ent: r.ent,
        user: r.user,
        field: "-".into(),
        vanilla: if vanilla { whole(r) } else { Value::Null },
        ours: if vanilla { Value::Null } else { whole(r) },
        fields: Vec::new(),
        seq: if vanilla { (Some(r.seq), None) } else { (None, Some(r.seq)) },
    };
    let extra = vs.get(n).map(|r| one_sided(r, true)).or_else(|| os.get(n).map(|r| one_sided(r, false)));
    match (first, extra) {
        (Some(u), Some(e)) => Some(if e.seq.0.is_some_and(|s| u.seq.0.is_some_and(|f| s < f)) { e } else { u }),
        (u, e) => u.or(e),
    }
}

/// Fields both sides recorded whose values differ, inputs before `ret`. A field only one side has
/// (a parameter ours names differently or cannot convert) is not compared.
pub fn differing(a: &Fields, b: &Fields, id: &dyn Fn(u64) -> Option<u64>) -> Vec<String> {
    let mut both: Vec<(&str, &Value, &Value)> = a.iter().filter_map(|(k, x)| Some((k, x, b.get(k)?))).collect();
    both.sort_by_key(|(k, _, _)| (*k == "ret", *k));
    both.into_iter().filter(|(_, x, y)| !same(x, y, id)).map(|(k, _, _)| k.to_owned()).collect()
}

pub use calldiff::same;

#[cfg(test)]
#[path = "probes_tests.rs"]
mod tests;
