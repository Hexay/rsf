//! Paired records compared leaf by leaf (floats bit-exact, their ulps distance reported), and
//! every difference grouped by (prefab, field path) with counts and examples.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use serde::Serialize;

use super::allow::Allow;
use super::ids::{IdMap, Record, pair};
use super::tree::{Leaves, Val, group_path};

const EXAMPLES: usize = 3;

/// Examples kept per group: `STATEDIFF_EXAMPLES` (every row of a group, for analysis), else 3.
fn examples() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("STATEDIFF_EXAMPLES").ok().and_then(|v| v.parse().ok()).unwrap_or(EXAMPLES))
}

pub const MISSING: &str = "<missing>";
pub const EXTRA: &str = "<extra>";

#[derive(Debug, Clone, PartialEq)]
pub struct FieldDiff {
    pub path: String,
    pub vanilla: Option<Val>,
    pub ours: Option<Val>,
    pub ulps: Option<u64>,
}

/// Leaves that differ, either side absent included.
pub fn fields(v: &Leaves, o: &Leaves) -> Vec<FieldDiff> {
    let mut out: Vec<FieldDiff> = v
        .iter()
        .filter(|(k, a)| o.get(*k) != Some(a))
        .map(|(k, a)| {
            let b = o.get(k);
            FieldDiff { path: k.clone(), ulps: b.and_then(|b| ulps(a, b)), vanilla: Some(a.clone()), ours: b.cloned() }
        })
        .collect();
    out.extend(o.iter().filter(|(k, _)| !v.contains_key(*k)).map(|(k, b)| FieldDiff { path: k.clone(), vanilla: None, ours: Some(b.clone()), ulps: None }));
    out
}

/// Distance in representable values; ±0 are 0 apart.
pub fn ulps(a: &Val, b: &Val) -> Option<u64> {
    let ord32 = |x: u32| if x >> 31 == 1 { -i64::from(x & 0x7fff_ffff) } else { i64::from(x) };
    let ord64 = |x: u64| if x >> 63 == 1 { -i128::from(x & !(1 << 63)) } else { i128::from(x) };
    match (a, b) {
        (Val::F32(x), Val::F32(y)) => Some(ord32(*x).abs_diff(ord32(*y))),
        (Val::F64(x), Val::F64(y)) => Some(u64::try_from(ord64(*x).abs_diff(ord64(*y))).unwrap_or(u64::MAX)),
        _ => None,
    }
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Totals {
    pub vanilla: usize,
    pub ours: usize,
    pub paired: usize,
    /// Paired records with no difference left after the allow-list.
    pub equal: usize,
    pub differ: usize,
    pub missing: usize,
    pub extra: usize,
    /// Missing + extra records + differing fields of paired ones, allow-listed ones aside.
    pub differences: usize,
    pub allowed: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Example {
    pub vanilla_id: Option<u64>,
    pub ours_id: Option<u64>,
    pub path: String,
    pub vanilla: Option<String>,
    pub ours: Option<String>,
    pub ulps: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Group {
    pub prefab: String,
    pub path: String,
    pub count: usize,
    pub max_ulps: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub examples: Vec<Example>,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub totals: Totals,
    /// Most frequent first.
    pub groups: Vec<Group>,
    pub allowed: Vec<Group>,
}

#[derive(Default)]
struct Acc {
    groups: BTreeMap<(String, String), Group>,
    allowed: BTreeMap<(String, String), Group>,
}

impl Acc {
    /// Whether it was allowed.
    fn add(&mut self, allow: &Allow, (prefab, root): (&str, &str), ex: Example) -> bool {
        let path = group_path(&ex.path);
        let reason = allow.reason(prefab, root, &path, ex.ulps).map(str::to_owned);
        let into = if reason.is_some() { &mut self.allowed } else { &mut self.groups };
        let g = into.entry((prefab.to_owned(), path.clone())).or_insert_with(|| Group {
            prefab: prefab.to_owned(),
            path,
            count: 0,
            max_ulps: None,
            reason: reason.clone(),
            examples: Vec::new(),
        });
        g.count += 1;
        g.max_ulps = g.max_ulps.max(ex.ulps);
        if g.examples.len() < examples() {
            g.examples.push(ex);
        }
        reason.is_some()
    }
}

fn sorted(m: BTreeMap<(String, String), Group>) -> Vec<Group> {
    let mut v: Vec<Group> = m.into_values().collect();
    v.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| (&a.prefab, &a.path).cmp(&(&b.prefab, &b.path))));
    v
}

fn whole(id: (Option<u64>, Option<u64>), path: &str) -> Example {
    Example { vanilla_id: id.0, ours_id: id.1, path: path.into(), vanilla: None, ours: None, ulps: None }
}

/// Each record's root parent's prefab (its own when unparented, or when the parent is not saved).
fn root_prefabs(recs: &[Record]) -> Vec<u32> {
    let by_uid: HashMap<u64, usize> = recs.iter().enumerate().map(|(i, r)| (r.uid, i)).collect();
    let parent = |i: usize| match recs[i].leaves.get("parent.uid") {
        Some(Val::Id(_, p)) => by_uid.get(p).copied(),
        _ => None,
    };
    (0..recs.len())
        .map(|i| {
            let mut at = i;
            for _ in 0..16 {
                match parent(at) {
                    Some(p) => at = p,
                    None => break,
                }
            }
            recs[at].prefab
        })
        .collect()
}

/// `name`: a prefab id's group name (`short` prefab path).
pub fn report(van: &[Record], ours: &[Record], ids: &IdMap, allow: &Allow, name: &dyn Fn(u32) -> String) -> Report {
    let p = pair(van, ours, ids);
    let (van_root, ours_root) = (root_prefabs(van), root_prefabs(ours));
    let mut acc = Acc::default();
    let mut t = Totals { vanilla: van.len(), ours: ours.len(), paired: p.pairs.len(), missing: p.missing.len(), extra: p.extra.len(), ..Totals::default() };
    for &i in &p.missing {
        acc.add(allow, (&name(van[i].prefab), &name(van_root[i])), whole((Some(van[i].uid), None), MISSING));
    }
    for &j in &p.extra {
        acc.add(allow, (&name(ours[j].prefab), &name(ours_root[j])), whole((None, Some(ours[j].uid)), EXTRA));
    }
    for &(i, j) in &p.pairs {
        let prefab = name(van[i].prefab);
        let root = name(van_root[i]);
        let mut differs = false;
        for f in fields(&ids.translate(&van[i].leaves), &ours[j].leaves) {
            let ex = Example {
                vanilla_id: Some(van[i].uid),
                ours_id: Some(ours[j].uid),
                path: f.path,
                vanilla: f.vanilla.as_ref().map(Val::show),
                ours: f.ours.as_ref().map(Val::show),
                ulps: f.ulps,
            };
            differs |= !acc.add(allow, (&prefab, &root), ex);
        }
        if differs { t.differ += 1 } else { t.equal += 1 }
    }
    let (groups, allowed) = (sorted(acc.groups), sorted(acc.allowed));
    t.differences = groups.iter().map(|g| g.count).sum();
    t.allowed = allowed.iter().map(|g| g.count).sum();
    Report { totals: t, groups, allowed }
}

/// `--show`: a vanilla net id — every leaf of that record (ids translated) beside its pair's, `!`
/// on differing ones; else a group name — the differing leaves of each paired record of it.
pub fn show(van: &[Record], ours: &[Record], ids: &IdMap, name: &dyn Fn(u32) -> String, what: &str) -> String {
    let mut s = String::new();
    // `ours:<net id>`: one of our records; `ours~<text>` / `vanilla~<text>`: the leaves showing it.
    if let Some(Ok(id)) = what.strip_prefix("ours:").map(str::parse::<u64>) {
        for r in ours.iter().filter(|r| r.uid == id) {
            all_leaves(&mut s, &format!("ours {id} ({})", name(r.prefab)), r);
        }
        return s;
    }
    for (side, recs) in [("ours", ours), ("vanilla", van)] {
        let Some(text) = what.strip_prefix(side).and_then(|w| w.strip_prefix('~')) else { continue };
        for r in recs {
            for (k, v) in &r.leaves {
                if v.show().contains(text) {
                    let _ = writeln!(s, "{side} {} ({}) {k}: {}", r.uid, name(r.prefab), v.show());
                }
            }
        }
        return s;
    }
    let id = what.parse::<u64>().ok();
    let p = pair(van, ours, ids);
    for &(i, j) in &p.pairs {
        if id.map_or(name(van[i].prefab) != what, |id| van[i].uid != id) {
            continue;
        }
        let (v, o) = (ids.translate(&van[i].leaves), &ours[j].leaves);
        let mut keys: Vec<&String> = v.keys().chain(o.keys().filter(|k| !v.contains_key(*k))).collect();
        keys.sort();
        let _ = writeln!(s, "== show {} → {}", van[i].uid, ours[j].uid);
        for k in keys {
            let (a, b) = (v.get(k), o.get(k));
            if id.is_none() && a == b {
                continue;
            }
            let cell = |x: Option<&Val>| x.map_or("-".into(), Val::show);
            let _ = writeln!(s, "{} {k}: {} | {}", if a == b { ' ' } else { '!' }, cell(a), cell(b));
        }
    }
    // Unpaired: a vanilla id prints every leaf; a group lists its records (one `--show` each).
    match id {
        Some(id) => p.missing.iter().filter(|&&i| van[i].uid == id).for_each(|&i| all_leaves(&mut s, &format!("vanilla only {id} ({})", name(van[i].prefab)), &van[i])),
        None => {
            for (side, recs, idx, hint) in [("vanilla only", van, &p.missing, ""), ("ours only", ours, &p.extra, "ours:")] {
                for r in idx.iter().map(|&k| &recs[k]).filter(|r| name(r.prefab) == what) {
                    let _ = writeln!(s, "== {side} {} ({} leaves; --show {hint}{})", r.uid, r.leaves.len(), r.uid);
                }
            }
        }
    }
    if s.is_empty() {
        s = format!("--show {what}: no vanilla record with that id or group\n");
    }
    s
}

fn all_leaves(s: &mut String, title: &str, r: &Record) {
    let _ = writeln!(s, "== show {title}");
    let mut keys: Vec<_> = r.leaves.iter().collect();
    keys.sort_by(|a, b| a.0.cmp(b.0));
    for (k, v) in keys {
        let _ = writeln!(s, "  {k}: {}", v.show());
    }
}

impl Report {
    /// The `== state` lines: totals and the `top` groups.
    pub fn text(&self, top: usize) -> String {
        let t = &self.totals;
        let mut s = format!(
            "\n== state: vanilla {} / ours {} entities, {} paired ({} equal, {} differ), {} missing, {} extra; {} differences, {} allowed\n",
            t.vanilla, t.ours, t.paired, t.equal, t.differ, t.missing, t.extra, t.differences, t.allowed
        );
        for g in self.groups.iter().take(top) {
            _ = writeln!(s, "  {}× {} {}{} — {}", g.count, g.prefab, g.path, ulps_note(g.max_ulps), example(g));
        }
        if self.groups.len() > top {
            _ = writeln!(s, "  … {} more groups", self.groups.len() - top);
        }
        s
    }
}

fn ulps_note(u: Option<u64>) -> String {
    u.map_or(String::new(), |u| format!(" (≤ {u} ulps)"))
}

/// The first example on one line.
pub fn example(g: &Group) -> String {
    let Some(e) = g.examples.first() else { return String::new() };
    let id = |x: Option<u64>| x.map_or("-".into(), |x| x.to_string());
    let v = |x: &Option<String>| x.clone().unwrap_or_else(|| "absent".into());
    if g.path == MISSING || g.path == EXTRA {
        return format!("e.g. vanilla {} ours {}", id(e.vanilla_id), id(e.ours_id));
    }
    format!("e.g. {}→{} {}: vanilla {} ours {}", id(e.vanilla_id), id(e.ours_id), e.path, v(&e.vanilla), v(&e.ours))
}
