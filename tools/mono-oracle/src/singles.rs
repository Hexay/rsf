//! One-field alterations of a seed: the plausible ones (rsf_vectors::tier), and they name the field that matters
//! (docs/oracle/BATCH.md § Inputs). Only fields the fn can read.

use std::collections::BTreeSet;

use rsf_vectors::Vector;
use rsf_vectors::reads::{self, Kind};
use serde_json::Value;

use crate::inputs::Rng;
use crate::ranges::{Ranges, arg_key, pinned};
use crate::vfuzz::wiring;

/// Recorded values tried per field, drawn from all of them.
const VALUES: usize = 4;

/// Up to `cap` of `v`'s one-field alterations, drawn evenly when there are more.
pub fn singles(v: &Vector, ranges: &Ranges, frozen: &BTreeSet<String>, cap: usize, r: &mut Rng) -> Vec<Vector> {
    let mut edits: Vec<(Option<usize>, &String, Value)> = Vec::new();
    for (i, n) in v.pre.nodes.iter().enumerate() {
        for (k, x) in &n.v {
            let full = format!("{}.{k}", n.ty);
            if !frozen.contains(&full) && reads::can(v, k) {
                edits.extend(values(v, &n.ty, &full, k, x, ranges, r).into_iter().map(|e| (Some(i), k, e)));
            }
        }
    }
    for (k, x) in &v.args {
        edits.extend(values(v, &format!("arg:{}", v.f), &arg_key(&v.f, k), k, x, ranges, r).into_iter().map(|e| (None, k, e)));
    }
    let n = edits.len().min(cap);
    for i in 0..n {
        let j = i + r.below((edits.len() - i) as u64) as usize;
        edits.swap(i, j);
    }
    edits.truncate(n);
    let alter = |(at, k, e): (Option<usize>, &String, Value)| {
        let mut w = v.clone();
        match at {
            Some(i) => w.pre.nodes[i].v.insert(k.clone(), e),
            None => w.args.insert(k.clone(), e),
        };
        w
    };
    edits.into_iter().map(alter).collect()
}

/// The other values of one field: a bool's, each defined flag flipped, each defined enum value, some recorded ones.
fn values(v: &Vector, owner: &str, full: &str, path: &str, old: &Value, ranges: &Ranges, r: &mut Rng) -> Vec<Value> {
    let reference = |x: &Value| x.as_u64().is_some_and(|i| v.pre.node(i).is_some());
    if wiring(path) || pinned(path) || old.is_null() || old.is_object() || reference(old) {
        return Vec::new();
    }
    if let Value::Bool(b) = old {
        return vec![Value::Bool(!b)];
    }
    match (reads::kind(owner, path), old.as_i64()) {
        // an int enum's bit 31 is its sign, as recordings write it
        (Some(Kind::Flags(mask)), Some(x)) => (0..64)
            .filter(|b| mask >> b & 1 == 1)
            .map(|b| Value::from(x ^ if b == 31 { i64::from(i32::MIN) } else { 1 << b }))
            .collect(),
        (Some(Kind::Values(all)), Some(x)) => all.iter().filter(|y| **y != x).map(|y| Value::from(*y)).collect(),
        _ => {
            let seen: Vec<&Value> = ranges.recorded(full).iter().filter(|x| *x != old && !reference(x)).collect();
            (0..VALUES.min(seen.len())).map(|_| seen[r.below(seen.len() as u64) as usize].clone()).collect()
        }
    }
}
