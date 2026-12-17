//! What the decompiled code says about a recorded path: whether a fn can read it, and the enum it holds.
//! Both tables come from tools/vector-reads.py.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use crate::format::Vector;

fn lines(t: &'static str) -> impl Iterator<Item = &'static str> {
    t.lines().filter(|l| !l.starts_with('#'))
}

#[derive(Default)]
struct Row {
    /// Folded member names it reads by calls that run whatever else is around.
    direct: HashSet<&'static str>,
    /// … only through an override on another object (`*`: any).
    over: HashSet<&'static str>,
    invokes: bool,
}

/// fn → type of `this` → what it can read; the row `*` names every member any method reads.
static READS: LazyLock<HashMap<&str, HashMap<&str, Row>>> = LazyLock::new(|| {
    fn set(s: &'static str) -> HashSet<&'static str> {
        s.split(',').filter(|x| !x.is_empty()).collect()
    }
    let mut out: HashMap<&str, HashMap<&str, Row>> = HashMap::new();
    for l in lines(include_str!("../../../data/vectors/reads.tsv")) {
        if let [f, this, direct, over, invokes] = l.split('\t').collect::<Vec<_>>()[..] {
            out.entry(f).or_default().insert(this, Row { direct: set(direct), over: set(over), invokes: invokes == "1" });
        }
    }
    out
});

/// How a fn can come to read a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    No,
    Direct,
    /// Only if it calls an override on an object other than `this`.
    Override,
    /// The fn, its `this` or the path isn't in the table: counts as read.
    Unknown,
}

/// What an enum path can hold.
pub enum Kind {
    /// A `[Flags]` enum's defined bits.
    Flags(u64),
    Values(Vec<i64>),
}

static KINDS: LazyLock<HashMap<&str, Kind>> = LazyLock::new(|| {
    let row = |l: &'static str| {
        let mut c = l.rsplitn(3, '\t');
        let (of, kind, path) = (c.next()?, c.next()?, c.next()?);
        let values = || of.split(',').filter_map(|x| x.parse().ok()).collect();
        Some((path, if kind == "flags" { Kind::Flags(of.parse().ok()?) } else { Kind::Values(values()) }))
    };
    lines(include_str!("../../../data/vectors/enum-paths.tsv")).filter_map(row).collect()
});

/// `owner` = a node's type or `arg:<fn>`.
pub fn kind(owner: &str, path: &str) -> Option<&'static Kind> {
    KINDS.get(format!("{owner}\t{path}").as_str())
}

/// As tools/vector-reads.py `fold`: `<X>k__BackingField`, `_x`, `m_x` and `X` are one member.
fn fold(seg: &str) -> String {
    let s = seg.split('@').next().unwrap_or(seg);
    let s = s.strip_prefix('<').and_then(|s| s.strip_suffix(">k__BackingField")).unwrap_or(s);
    s.strip_prefix("m_").or_else(|| s.strip_prefix('_')).unwrap_or(s).to_lowercase()
}

fn row(v: &Vector) -> Option<&'static Row> {
    let this = v.this().map_or("", |n| n.ty.as_str());
    READS.get(v.f.replace('+', ".").as_str())?.get(this)
}

/// Whether `v`'s fn, on `v`'s `this`, may load `path`: by its last segment the code names at all (`items.Count` → `items`).
pub fn how(v: &Vector, path: &str) -> Read {
    let Some(row) = row(v) else { return Read::Unknown };
    let every = &READS["*"][""].direct;
    match path.rsplit('.').map(fold).find(|s| every.contains(s.as_str())) {
        None => Read::Unknown,
        Some(s) if row.direct.contains(s.as_str()) => Read::Direct,
        Some(s) if row.over.contains("*") || row.over.contains(s.as_str()) => Read::Override,
        Some(_) => Read::No,
    }
}

pub fn can(v: &Vector, path: &str) -> bool {
    how(v, path) != Read::No
}

/// Whether the fn can call a delegate, whose reads [`how`] doesn't see.
pub fn invokes(v: &Vector) -> bool {
    row(v).is_some_and(|r| r.invokes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vector(f: &str, this: &str) -> Vector {
        let line = serde_json::json!({ "fn": f, "ent": 9, "src": "t#1", "pre": { "nodes": [{ "id": 9, "type": this, "v": {} }] }, "post": {} });
        crate::format::parse(&line.to_string(), std::path::Path::new("")).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_getter_reads_its_own_field_only() {
        let v = vector("IOEntity.GetPassthroughAmount", "CableTunnel");
        assert_eq!(how(&v, "currentEnergy"), Read::Direct);
        assert_eq!(how(&v, "RFManager._listeners"), Read::No, "another class's override reads it");
        assert!(can(&vector("No.Such", "X"), "lifestate"), "unknown counts as read");
        assert!(matches!(kind("ANDSwitch", "flags"), Some(Kind::Flags(_))));
    }
}
