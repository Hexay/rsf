//! `synth`'s second pass for a fn whose every in-range input was a no-op (a guard or getter that returns
//! false on every recorded state): single-field edits past the observed range (docs/oracle/BATCH.md
//! § Inputs). Only edits vanilla acts on are kept, so each one names the state that flips the fn.

use std::collections::BTreeSet;

use rsf_vectors::Vector;
use serde_json::Value;

use crate::ranges::pinned;
use crate::vfuzz::wiring;

/// Bits toggled in a flag-like int (`flags`, `playerFlags`, `modelState.flags`): BaseEntity.Flags spans 31.
const FLAG_BITS: u32 = 31;

fn flag_like(path: &str) -> bool {
    path.rsplit('.').next().is_some_and(|f| f.to_ascii_lowercase().ends_with("flags"))
}

fn edits(path: &str, v: &Value) -> Vec<Value> {
    match v {
        Value::Bool(b) => vec![Value::Bool(!b)],
        Value::Number(n) if n.is_i64() || n.is_u64() => {
            let x = n.as_i64().unwrap_or(0);
            if flag_like(path) {
                (0..FLAG_BITS).map(|b| Value::from(x ^ (1 << b))).collect()
            } else {
                [0, 1, -1, x + 1, x - 1, 10, 100].into_iter().filter(|y| *y != x && (*y >= 0 || !n.is_u64())).map(Value::from).collect()
            }
        }
        Value::String(s) if s.starts_with("0x") && s.len() == 10 => {
            ["0x00000000", "0x3f800000", "0xbf800000", "0x41200000", "0x447a0000"].iter().filter(|h| *h != s).map(|h| Value::from(*h)).collect()
        }
        _ => Vec::new(),
    }
}

/// Single-field variants of `v` (node fields, then args), at most `cap`.
// Gotcha: lazy, one clone alive at a time; a 12,000-field vector cloned per edit filled the box (2026-12-13)
pub fn variants(v: &Vector, frozen: &BTreeSet<String>, cap: usize) -> impl Iterator<Item = Vector> {
    let refs: BTreeSet<i64> = v.pre.nodes.iter().filter_map(|n| n.id).map(|i| i as i64).collect();
    let free = move |k: &str, x: &Value| !wiring(k) && !pinned(k) && !x.as_i64().is_some_and(|i| refs.contains(&i));
    let nodes = v.pre.nodes.iter().enumerate().flat_map(|(ni, n)| n.v.iter().map(move |(k, x)| (Some(ni), k, x)));
    nodes
        .chain(v.args.iter().map(|(k, x)| (None, k, x)))
        .filter(move |(ni, k, x)| free(k, x) && !ni.is_some_and(|i| frozen.contains(&format!("{}.{k}", v.pre.nodes[i].ty))))
        .flat_map(|(ni, k, x)| edits(k, x).into_iter().map(move |e| (ni, k, e)))
        .take(cap)
        .map(|(ni, k, e)| {
            let mut w = v.clone();
            match ni {
                Some(i) => w.pre.nodes[i].v.insert(k.clone(), e),
                None => w.args.insert(k.clone(), e),
            };
            w
        })
}
