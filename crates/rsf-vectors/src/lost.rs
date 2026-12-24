//! Values a vector's record doesn't hold though its key is there (docs/net/PROBES.md § Lost nulls): the old probe tap wrote
//! null for a type it had no form for, whatever it held; the fixed one (`enc`) writes `{"$unrecorded": <type>}`, and its nulls
//! are real. [`drop`] takes both out of a vector as it loads, so for every harness they were never recorded; [`blocked`]
//! refuses a vector whose fn reads one.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::{Map, Value};

use crate::format::{Vector, unrecorded};
use crate::reason;

/// What the fixed tap writes for a value it can't record.
const MARKER: &str = "$unrecorded";

/// The old tap's save snapshot reset it between `pre` and `post`: a change there is the tap's, though `pre` is right.
const CLEARED: &str = "_playerStateDirty";

/// A dropped `pre` value: its node's type (empty for a static), the key and the C# type.
#[derive(Debug, Clone, PartialEq)]
pub struct Lost {
    pub on: String,
    pub key: String,
    pub ty: String,
    /// `<declaring type>::<member>` of the key's end, when known.
    members: Vec<&'static str>,
    /// Its node carries a disk save.
    saved: bool,
    /// A longer key recorded some of what it holds.
    pub parts: bool,
}

fn rows(t: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    t.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect())
}

type Ends = Vec<(&'static str, &'static str)>;

/// tools/vector-lost.py: (node type, key) → (member, C# type), one per class of that name.
static KEYS: LazyLock<HashMap<(&str, &str), Ends>> = LazyLock::new(|| {
    let mut m: HashMap<_, Ends> = HashMap::new();
    for r in rows(include_str!("../../../data/vectors/lost-keys.tsv")) {
        if let [on, key, member, ty] = r[..] {
            m.entry((on, key)).or_default().push((member, ty));
        }
    }
    m
});

/// Same tool: fn → (member it reads, where its value comes from).
static READS: LazyLock<HashMap<&str, Ends>> = LazyLock::new(|| {
    let mut m: HashMap<_, Ends> = HashMap::new();
    for r in rows(include_str!("../../../data/vectors/lost-reads.tsv")) {
        if let [f, member, from] = r[..] {
            m.entry(f).or_default().push((member, from));
        }
    }
    m
});

fn nulls(x: &Value) -> bool {
    match x {
        Value::Null => true,
        Value::Array(a) => a.iter().any(nulls),
        Value::Object(o) => o.values().any(nulls),
        _ => false,
    }
}

/// The type the fixed tap's marker names, at any depth.
fn marked(x: &Value) -> Option<&str> {
    match x {
        Value::Array(a) => a.iter().find_map(marked),
        Value::Object(o) => o.get(MARKER).map(|t| t.as_str().unwrap_or("?")).or_else(|| o.values().find_map(marked)),
        _ => None,
    }
}

/// `on` is the node's type, empty for a static.
fn take(old: bool, on: &str, saved: bool, v: &mut Map<String, Value>, into: &mut Vec<Lost>) {
    let mut gone = Vec::new();
    v.retain(|key, x| {
        if old && key == CLEARED {
            return false;
        }
        let ends = KEYS.get(&(on, key.as_str())).filter(|_| old && nulls(x));
        let ty = match (ends, marked(x)) {
            (_, Some(t)) => t.to_owned(),
            (Some(e), _) => e[0].1.to_owned(),
            _ => return true,
        };
        // TODO: a marked key is in the table only when an old vector had it too, so a read of any other doesn't block yet
        let members = KEYS.get(&(on, key.as_str())).into_iter().flatten().map(|e| e.0).collect();
        gone.push(Lost { on: on.to_owned(), key: key.clone(), ty, members, saved, parts: false });
        false
    });
    for mut l in gone {
        l.parts = v.keys().any(|k| k.strip_prefix(l.key.as_str()).is_some_and(|r| r.starts_with('.')));
        if !into.contains(&l) {
            into.push(l);
        }
    }
}

/// Drops the unrecorded values; `pre`'s go into `v.lost`. A field `post` marks whole stays: vanilla wrote it, and not null
/// (check.rs `compare_fields`).
pub fn drop(v: &mut Vector) {
    let old = v.enc < 3;
    let (mut read, mut written) = (Vec::new(), Vec::new());
    for n in v.pre.nodes.iter_mut() {
        take(old, &n.ty, n.save.is_some(), &mut n.v, &mut read);
    }
    for n in v.post.nodes.iter_mut() {
        let set: Vec<_> = n.v.iter().filter(|(_, x)| unrecorded(x)).map(|(k, x)| (k.clone(), x.clone())).collect();
        take(old, &n.ty, n.save.is_some(), &mut n.v, &mut written);
        n.v.extend(set);
    }
    take(old, "", false, &mut v.pre.s, &mut read);
    take(old, "", false, &mut v.post.s, &mut written);
    take(old, "", false, &mut v.args, &mut read);
    if v.ret.as_ref().is_some_and(|r| marked(r).is_some()) {
        v.ret = None;
    }
    v.lost = read;
}

/// The skip reason when vanilla's fn, or a direct callee it recorded, reads a value [`drop`] took that nothing else tells:
/// no save carries it, no prefab fixes it and no longer key recorded its parts.
pub fn blocked(v: &Vector) -> Option<String> {
    std::iter::once(&v.f).chain(v.calls.iter().map(|c| &c.f)).find_map(|f| {
        let name = f.replace('+', ".");
        READS.get(name.as_str())?.iter().filter(|r| r.1 != "prefab").find_map(|(m, from)| {
            let l = v.lost.iter().find(|l| l.members.contains(m) && !l.parts && !(*from == "saved" && l.saved))?;
            Some(reason::detail(reason::unrecorded(m.replace("::", ".")), format!("{} on {}, read by {f}", l.ty, l.on)))
        })
    })
}

#[cfg(test)]
#[path = "lost_tests.rs"]
mod tests;
