//! What a passing vector may count as proof (docs/oracle/BATCH.md § Proof): the fns whose vectors lack their
//! return, and the save leaves a fn writes. Both tables are per fn, read off the decompiled code.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use crate::check::{Observed, Port};
use crate::format::{Node, Vector};
use crate::proto::{Schema, group_path};

/// tools/vector-returns.py
static RETURNS: LazyLock<BTreeSet<&str>> = LazyLock::new(|| rows(include_str!("../../../data/vectors/returns.tsv")).map(|(f, _)| f).collect());

static SAVE_WRITES: LazyLock<BTreeMap<&str, Vec<&str>>> = LazyLock::new(|| {
    let mut m: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (f, leaf) in rows(include_str!("../../../data/vectors/save-writes.tsv")) {
        m.entry(f).or_default().push(leaf);
    }
    m
});

fn rows(t: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    t.lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let mut c = l.split('\t');
        Some((c.next()?, c.next()?))
    })
}

/// A value-returning fn's vector without its return: no evidence for the fn.
pub fn lacks_return(v: &Vector, obs: &Observed) -> bool {
    v.ret.is_none() && !v.oracle && (RETURNS.contains(v.f.as_str()) || obs.ret.as_ref().is_some_and(|r| !r.is_null()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Save {
    /// No compared leaf changed: a clock read at save time moved it.
    Drift,
    /// A compared leaf changed, none `data/vectors/save-writes.tsv` says the fn writes.
    Unlisted,
    Written,
}

/// What `pre`'s save changing to `post`'s shows about `f`.
pub fn save(port: &dyn Port, f: &str, pre: &Node, post: &Node) -> Save {
    let Some(mut changed) = port.schema().and_then(|s| changed_leaves(s, pre, post)) else { return Save::Unlisted };
    changed.retain(|k| !port.ignored(&pre.ty, k));
    let written = SAVE_WRITES.get(f).map_or(&[][..], Vec::as_slice);
    if changed.is_empty() {
        Save::Drift
    } else if changed.iter().any(|k| written.iter().any(|w| under(k, w))) {
        Save::Written
    } else {
        Save::Unlisted
    }
}

/// The leaves the two saves differ in; `None` when either is missing or doesn't decode.
pub fn changed_leaves(schema: &Schema, pre: &Node, post: &Node) -> Option<Vec<String>> {
    let leaves = |n: &Node| crate::save::decode(schema, n.save.as_deref()?).ok();
    let (a, b) = (leaves(pre)?, leaves(post)?);
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    Some(keys.into_iter().filter(|k| a.get(*k) != b.get(*k)).cloned().collect())
}

/// `k` is `w` or a leaf below it (indices aside).
pub fn under(k: &str, w: &str) -> bool {
    let k = group_path(k);
    k.strip_prefix(w).is_some_and(|r| r.is_empty() || r.starts_with(['.', '[']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_parse() {
        assert!(RETURNS.contains("MiningQuarry.FuelCheck") && !RETURNS.contains("BasePlayer.Heal"));
        assert_eq!(SAVE_WRITES["BasePlayer.Heal"], ["baseCombat.health", "basePlayer.metabolism.health"]);
    }

    #[test]
    fn a_leaf_is_under_its_group_only() {
        assert!(under("baseEntity.pos.x", "baseEntity.pos") && under("a.b[].c", "a.b") && under("a.b", "a.b"));
        assert!(!under("baseEntity.position", "baseEntity.pos"));
    }
}
