//! [`super::ServerPort`]'s `Port::read_by_vanilla`: the fn's vanilla read set is its rsre packet's closure
//! (`out/packets/26139947/<fn>.json`, tools/rsre/README.md § packet), every method's `Reads` and `Statics`
//! by field name. Bounded (depth, `shared` callees not followed), so a miss says "not read" and the fail
//! stays real; a name read on another type says "read". No packet: unknown.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

/// Field names a fn's closure reads: instance (`Reads`) and static (`Statics`).
#[derive(Default)]
pub struct Reads {
    pub fields: HashSet<String>,
    pub statics: HashSet<String>,
}

impl Reads {
    fn load(f: &str) -> Option<Self> {
        let p = super::ServerPort::root().join("out/packets/26139947").join(format!("{f}.json"));
        let j: Value = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
        let mut r = Self::default();
        for m in j.get("Methods")?.as_array()? {
            let names = |k: &str| m.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
            r.fields.extend(names("Reads").filter_map(|k| Some(k.split_once("::")?.1.to_owned())));
            r.statics.extend(names("Statics").filter_map(|k| Some(k.split_once("::")?.1.to_owned())));
        }
        Some(r)
    }
}

/// `n` or its auto-property's backing field.
fn has(set: &HashSet<String>, n: &str) -> bool {
    set.contains(n) || set.contains(&format!("<{n}>k__BackingField"))
}

/// [`judge`] on `f`'s packet, loaded once per fn.
pub fn read_by_vanilla(f: &str, u: &str) -> Option<bool> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Reads>>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Mutex::default).lock().ok()?;
    judge(cache.entry(f.to_owned()).or_insert_with(|| Reads::load(f)).as_ref()?, u)
}

/// `u` is an `Observed::unmodelled` entry: `pre <Type>.<key path>: …` or `pre static <Type>.<static>[.<field>…]: …`.
/// A node key's leaf field must be read; a static path's leaf and some static on it.
pub fn judge(r: &Reads, u: &str) -> Option<bool> {
    let path = u.strip_prefix("pre ")?.split(':').next()?;
    let (stat, path) = path.strip_prefix("static ").map_or((false, path), |p| (true, p));
    let segs: Vec<&str> = path.split('.').filter(|s| !s.bytes().all(|b| b.is_ascii_digit())).collect();
    let leaf = *segs.last()?;
    let leaf_read = has(&r.fields, leaf) || has(&r.statics, leaf);
    Some(leaf_read && (!stat || segs.iter().skip(1).any(|s| has(&r.statics, s))))
}
