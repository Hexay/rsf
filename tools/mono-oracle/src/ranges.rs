//! Observed ranges for `synth`'s mutations (docs/oracle/BATCH.md § Inputs): every value the seed vectors
//! hold per `Type.path` (node fields) and `arg:Fn.name` (args). A mutation stays inside them: an observed
//! value, or for ints and f32 bits a value between the observed min and max. An array (a Vector3, a
//! Quaternion, a list) is one value: only whole observed arrays (a component-wise draw made non-unit
//! rotations ours normalizes and the oracle's Transform stub doesn't). Kept as recorded: wiring
//! (vfuzz::wiring), poses and collection members (`pinned`), values holding a node's net id
//! (references), nulls, doubles, anything observed once.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};

use rsf_vectors::Vector;
use serde_json::{Map, Value};

use crate::inputs::Rng;
use crate::vfuzz::wiring;

/// Distinct values kept per key; past it only the numeric range grows.
const MAX_VALS: usize = 64;

#[derive(Default)]
struct Obs {
    vals: Vec<Value>,
    ints: Option<(i64, i64)>,
    floats: Option<(f32, f32)>,
}

fn f32_hex(v: &Value) -> Option<f32> {
    let h = v.as_str()?.strip_prefix("0x").filter(|h| h.len() == 8)?;
    u32::from_str_radix(h, 16).ok().map(f32::from_bits).filter(|f| f.is_finite())
}

impl Obs {
    fn add(&mut self, v: &Value) {
        if v.is_null() {
            return;
        }
        if self.vals.len() < MAX_VALS && !self.vals.contains(v) {
            self.vals.push(v.clone());
        }
        if let Some(i) = v.as_i64() {
            self.ints = Some(self.ints.map_or((i, i), |(a, b)| (a.min(i), b.max(i))));
        } else if let Some(f) = f32_hex(v) {
            self.floats = Some(self.floats.map_or((f, f), |(a, b)| (a.min(f), b.max(f))));
        }
    }

    fn draw(&self, old: &Value, r: &mut Rng) -> Value {
        if self.vals.len() < 2 || r.below(3) == 0 {
            return self.vals.get(r.below(self.vals.len().max(1) as u64) as usize).cloned().unwrap_or_else(|| old.clone());
        }
        match (old, self.ints, self.floats) {
            (Value::Number(n), Some((lo, hi)), _) if n.is_i64() || n.is_u64() => {
                let span = (hi - lo) as u64 + 1;
                Value::from(lo + r.below(span.max(1)) as i64)
            }
            (Value::String(_), _, Some((lo, hi))) if f32_hex(old).is_some() => {
                let x = match r.below(4) {
                    0 => lo,
                    1 => hi,
                    _ => lo + (r.sym(0.5) + 0.5) * (hi - lo),
                };
                Value::from(format!("0x{:08x}", x.clamp(lo, hi).to_bits())) // clamp-ok: lo ≤ hi by construction
            }
            _ => self.vals[r.below(self.vals.len() as u64) as usize].clone(),
        }
    }
}

#[derive(Default)]
pub struct Ranges(HashMap<String, Obs>);

impl Ranges {
    pub fn of(seeds: &[Vector]) -> Self {
        let mut r = Ranges::default();
        for v in seeds {
            for n in &v.pre.nodes {
                for (k, x) in &n.v {
                    r.add(&format!("{}.{k}", n.ty), x);
                }
            }
            for (k, x) in &v.args {
                r.add(&arg_key(&v.f, k), x);
            }
        }
        r
    }

    /// A hash of the ranges `seeds`' keys draw from: their mutations change when it does.
    pub fn fingerprint(&self, seeds: &[Vector]) -> u64 {
        let mut keys = BTreeSet::new();
        for v in seeds {
            for n in &v.pre.nodes {
                keys.extend(n.v.keys().map(|k| format!("{}.{k}", n.ty)));
            }
            keys.extend(v.args.keys().map(|k| arg_key(&v.f, k)));
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for k in &keys {
            let Some(o) = self.0.get(k) else { continue };
            k.hash(&mut h);
            o.vals.iter().for_each(|x| x.to_string().hash(&mut h));
            o.ints.hash(&mut h);
            o.floats.map(|(a, b)| (a.to_bits(), b.to_bits())).hash(&mut h);
        }
        h.finish()
    }

    /// Values recorded for `key`, up to `MAX_VALS`.
    pub fn recorded(&self, key: &str) -> &[Value] {
        self.0.get(key).map_or(&[], |o| &o.vals)
    }

    fn add(&mut self, key: &str, v: &Value) {
        if !v.is_object() {
            self.0.entry(key.to_owned()).or_default().add(v);
        }
    }

    fn draw(&self, key: &str, old: &Value, refs: &HashSet<i64>, r: &mut Rng) -> Value {
        let reference = |x: &Value| x.as_i64().is_some_and(|i| refs.contains(&i));
        let keep = match old {
            Value::Array(a) => a.iter().any(reference),
            x => x.is_null() || reference(x),
        };
        match old {
            Value::Object(_) => old.clone(),
            x if keep => x.clone(),
            // an itemid between two others names no definition
            x if key == "Item.info" => self.0.get(key).and_then(|o| o.vals.get(r.below(o.vals.len().max(1) as u64) as usize)).cloned().unwrap_or_else(|| x.clone()),
            x => self.0.get(key).map_or_else(|| x.clone(), |o| o.draw(x, r)),
        }
    }

    /// `v` with about `rate`% of its node fields and half its args redrawn; `frozen` (`Type.path`s
    /// the oracle can't build) kept.
    pub fn mutate(&self, v: &Vector, rate: u64, frozen: &BTreeSet<String>, r: &mut Rng) -> Vector {
        let refs: HashSet<i64> = v.pre.nodes.iter().filter_map(|n| n.id).map(|i| i as i64).collect();
        let mut m = v.clone();
        for n in &mut m.pre.nodes {
            let ty = n.ty.clone();
            self.mutate_map(&mut n.v, |k| format!("{ty}.{k}"), rate, frozen, &refs, r);
        }
        let f = v.f.clone();
        self.mutate_map(&mut m.args, |k| arg_key(&f, k), 50, frozen, &refs, r);
        m
    }

    fn mutate_map(&self, map: &mut Map<String, Value>, key: impl Fn(&str) -> String, rate: u64, frozen: &BTreeSet<String>, refs: &HashSet<i64>, r: &mut Rng) {
        for (k, x) in map.iter_mut() {
            let full = key(k);
            if wiring(k) || pinned(k) || frozen.contains(&full) || r.below(100) >= rate {
                continue;
            }
            *x = self.draw(&full, x, refs, r);
        }
    }
}

/// Paths a mutation would make inconsistent: a pose (ours builds it from the node's save, so a mutated field
/// is ignored there) and a collection member (`items.*.amount` and `items.*.uid` must keep one length).
pub fn pinned(path: &str) -> bool {
    // `uid`: what `{"item"|"container": uid}` args name (docs/net/PROBES.md § Vectors, items)
    path == "uid" || path.starts_with("transform.") || path.contains(".transform.") || path.split('.').any(|s| s == "*")
}

pub fn arg_key(f: &str, name: &str) -> String {
    format!("arg:{f}.{name}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vector(x: i64, f: &str) -> Vector {
        serde_json::from_value(serde_json::json!({
            "fn": "A.B", "ent": 9, "args": { "a": x },
            "pre": { "nodes": [{ "id": 9, "type": "A", "v": { "x": x, "f": f, "other": 9, "uid": 3 } }] },
            "post": {},
        }))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn mutations_stay_in_the_observed_range() {
        let seeds = [vector(2, "0x3f800000"), vector(10, "0x41200000")];
        let ranges = Ranges::of(&seeds);
        let mut r = Rng::new(1);
        for _ in 0..500 {
            let m = ranges.mutate(&seeds[0], 100, &BTreeSet::new(), &mut r);
            let n = &m.pre.nodes[0].v;
            let x = n["x"].as_i64().unwrap_or(-1);
            assert!((2..=10).contains(&x), "{x}");
            let f = f32_hex(&n["f"]).unwrap_or(-1.0);
            assert!((1.0..=10.0).contains(&f), "{f}");
            assert_eq!(n["other"], 9, "a value equal to a node id is a reference");
            assert_eq!(n["uid"], 3, "wiring");
            assert!((2..=10).contains(&m.args["a"].as_i64().unwrap_or(-1)));
        }
    }
}
