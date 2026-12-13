//! Values the old probe tap wrote as null whatever they held, because it had no form for their type (docs/net/PROBES.md
//! § Lost nulls). [`drop`] takes them out of a vector as it loads, so for every harness they were never recorded;
//! [`blocked`] refuses a vector whose fn reads one. A record with an `enc` version is from the fixed tap: its nulls are real.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde_json::{Map, Value};

use crate::format::{Node, Vector};
use crate::reason;

/// A dropped value: its node's type (`static` for a static), the key, the C# type.
#[derive(Debug, Clone, PartialEq)]
pub struct Lost {
    pub on: String,
    pub key: String,
    pub ty: &'static str,
    /// Its node carries a disk save.
    saved: bool,
}

struct Member {
    ty: &'static str,
    holders: HashSet<&'static str>,
}

fn rows(t: &'static str) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    t.lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let mut c = l.split('\t');
        Some((c.next()?, c.next()?, c.next()?))
    })
}

/// tools/vector-lost.py
static MEMBERS: LazyLock<HashMap<&str, Member>> = LazyLock::new(|| {
    let t = include_str!("../../../data/vectors/lost-members.tsv");
    rows(t).map(|(m, ty, on)| (m, Member { ty, holders: on.split(',').collect() })).collect()
});

/// Same tool: fn → the members it reads, and whether a disk save carries each.
static READS: LazyLock<HashMap<&str, Vec<(&str, bool)>>> = LazyLock::new(|| {
    let mut m: HashMap<&str, Vec<(&str, bool)>> = HashMap::new();
    for (f, member, saved) in rows(include_str!("../../../data/vectors/lost-reads.tsv")) {
        m.entry(f).or_default().push((member, saved == "saved"));
    }
    m
});

/// The member a key ends on: `a.b`, `a.b.*` and `a.b.0` → `b`.
fn member(key: &str) -> &str {
    key.rsplit('.').find(|s| *s != "*" && s.parse::<usize>().is_err()).unwrap_or(key)
}

fn nulls(x: &Value) -> bool {
    match x {
        Value::Null => true,
        Value::Array(a) => a.iter().any(nulls),
        Value::Object(o) => o.values().any(nulls),
        _ => false,
    }
}

/// The C# type when `key`'s null on a `on` is a lost value. A longer path's owner isn't recorded, so its name decides.
fn lost(on: &str, key: &str, x: &Value) -> Option<&'static str> {
    let m = MEMBERS.get(member(key)).filter(|_| nulls(x))?;
    (key.split('.').next() != Some(member(key)) || m.holders.contains(on)).then_some(m.ty)
}

fn take(on: &str, saved: bool, v: &mut Map<String, Value>, into: &mut Vec<Lost>) {
    v.retain(|key, x| {
        let Some(ty) = lost(on, key, x) else { return true };
        if !into.iter().any(|l| l.on == on && l.key == *key && l.saved == saved) {
            into.push(Lost { on: on.to_owned(), key: key.clone(), ty, saved });
        }
        false
    });
}

/// Drops the lost values from `pre` and `post`; `pre`'s go into `v.lost`. Args of such types weren't recorded by default.
pub fn drop(v: &mut Vector) {
    if v.enc.is_some() {
        return;
    }
    let mut gone = Vec::new();
    for Node { ty, v, save, .. } in v.pre.nodes.iter_mut() {
        take(ty, save.is_some(), v, &mut gone);
    }
    // a write of one is only missing from the compare, so it blocks nothing
    let mut written = Vec::new();
    for Node { ty, v, .. } in v.post.nodes.iter_mut() {
        take(ty, false, v, &mut written);
    }
    for (s, into) in [(&mut v.pre.s, &mut gone), (&mut v.post.s, &mut written)] {
        s.retain(|key, x| {
            let on = key.rsplit('.').nth(1).unwrap_or_default().to_owned();
            let Some(ty) = MEMBERS.get(member(key)).filter(|m| nulls(x) && m.holders.contains(on.as_str())).map(|m| m.ty) else { return true };
            into.push(Lost { on, key: key.clone(), ty, saved: false });
            false
        });
    }
    v.lost = gone;
}

/// The skip reason when vanilla's fn, or a direct callee it recorded, reads a value [`drop`] took and no save carries it.
pub fn blocked(v: &Vector) -> Option<String> {
    let fns = std::iter::once(&v.f).chain(v.calls.iter().map(|c| &c.f));
    let reads = fns.flat_map(|f| READS.get(f.replace('+', ".").as_str()).into_iter().flatten().map(move |r| (f, r)));
    reads.into_iter().find_map(|(f, &(m, saved))| {
        let l = v.lost.iter().find(|l| member(&l.key) == m && !(saved && l.saved))?;
        Some(reason::detail(reason::unrecorded(format!("{}.{}", l.on, l.key)), format!("{} the old tap wrote as null, read by {f}", l.ty)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn vector(f: &str, enc: Option<u32>, ty: &str, v: Value, save: Option<&str>) -> Vector {
        let mut node = json!({ "id": 1, "type": ty, "v": v });
        if let Some(s) = save {
            node["save"] = s.into();
        }
        let mut line = json!({ "fn": f, "ent": 1, "src": "r#1", "pre": { "nodes": [node] }, "post": { "nodes": [{ "id": 1, "type": ty, "v": v }] } });
        if let Some(e) = enc {
            line["enc"] = e.into();
        }
        crate::format::parse(&line.to_string(), std::path::Path::new("")).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn an_old_taps_null_goes_by_the_members_type() {
        let v = vector("A.B", None, "Elevator", json!({ "liftEntity": null, "liftEntity.uid": null, "Floor": null }), None);
        let keys = |n: &Node| n.v.keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(&v.pre.nodes[0]), ["Floor", "liftEntity.uid"], "a path to its uid was recorded right");
        assert_eq!(keys(&v.post.nodes[0]), ["Floor", "liftEntity.uid"]);
        assert_eq!(v.lost.iter().map(|l| (l.key.as_str(), l.ty)).collect::<Vec<_>>(), [("liftEntity", "EntityRef")]);
        let other = vector("A.B", None, "ElevatorStatic", json!({ "ownerElevator": null }), None);
        assert!(other.lost.is_empty(), "a plain reference there");
        let set = vector("A.B", None, "Elevator", json!({ "liftEntity": 5 }), None);
        assert!(set.lost.is_empty());
        let new = vector("A.B", Some(3), "Elevator", json!({ "liftEntity": null }), None);
        assert_eq!(keys(&new.pre.nodes[0]), ["liftEntity"], "the fixed tap's null is real");
    }

    #[test]
    fn a_fn_that_reads_one_is_refused_unless_the_save_has_it() {
        let at = |f: &str, save| blocked(&vector(f, None, "Elevator", json!({ "liftEntity": null }), save));
        assert_eq!(reason::group(&at("Elevator.Save", None).unwrap_or_default()), "unrecorded: Elevator.liftEntity");
        assert_eq!(at("Elevator.Save", Some("")), None);
        assert_eq!(at("BaseEntity.HasSlot", None), None, "it doesn't read it");
    }
}
