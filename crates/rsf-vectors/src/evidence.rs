//! What a passing vector may count as proof (docs/oracle/BATCH.md § Proof): the fns whose vectors lack their
//! return, and the save leaves a fn writes. Both tables are per fn, read off the decompiled code.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use serde_json::{Map, Value};

use crate::check::{Observed, Port};
use crate::format::{Node, Vector};
use crate::proto::{Schema, group_path};
use crate::tier::Origin;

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

/// tools/vector-outcomes.py: fn (nested types with `.`) → (bool, enum or other; constant, one or many).
static OUTCOMES: LazyLock<HashMap<&str, (&str, &str)>> = LazyLock::new(|| {
    let t = include_str!("../../../data/vectors/outcomes.tsv");
    t.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t').and_then(|(f, r)| Some((f, r.split_once('\t')?)))).collect()
});

fn outcomes(f: &str) -> Option<(&'static str, &'static str)> {
    OUTCOMES.get(f.replace('+', ".").as_str()).copied()
}

/// What a fn's passing returns show about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Returns {
    /// Neither a bool nor an enum fn.
    NotJudged,
    /// Its IL body is a constant return and nothing else: one compared return is its whole behaviour.
    Constant,
    /// Its IL returns one value, but does more: an effect has to pair.
    OneValue,
    /// Two different returns matched.
    Two,
    /// Only one of the values it can return matched, or none: not verified, whatever else it did.
    One,
}

/// The two-outcome rule (docs/oracle/BATCH.md § Proof). `rets` = vanilla's `ret` of each passing vector of `f`;
/// a null (threw or returned null) is no outcome.
pub fn returns<'a>(f: &str, rets: impl IntoIterator<Item = &'a Value>) -> Returns {
    let seen: Vec<&Value> = rets.into_iter().filter(|r| !r.is_null()).collect();
    let (kind, values) = outcomes(f).unwrap_or(("other", "many"));
    match values {
        "constant" => Returns::Constant,
        _ if kind == "other" && !seen.iter().any(|r| r.is_boolean()) => Returns::NotJudged,
        "one" => Returns::OneValue,
        _ if seen.iter().any(|r| *r != seen[0]) => Returns::Two,
        _ => Returns::One,
    }
}

/// A passing vector, as [`proof`] weighs it.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Pass {
    pub ret: Option<Value>,
    pub origin: Origin,
    /// The generator's label of a state it made.
    #[serde(default)]
    pub tier: Option<String>,
    /// Some value it wrote or returned was compared (paired.rs).
    pub paired: bool,
    /// [`crate::tier::Tier::stood`].
    #[serde(default)]
    pub stood: bool,
}

/// Whether a fn's passes prove it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proof {
    /// `second`: the tier the second return came from, when the recordings alone show one.
    Proven { second: Option<String> },
    /// No pass compared a value.
    Unpaired,
    /// Every pass that shows something ran on an unlikely state.
    OnlyUnlikely,
    /// … or on one with a stand-in.
    OnlyStandIns,
    /// [`Returns::One`].
    OneReturn,
}

/// The rule for every fn, whatever its vectors' source (docs/oracle/BATCH.md § Proof). A fail on a recorded or
/// plausible state fails the fn before this is asked.
pub fn proof(f: &str, passes: &[Pass]) -> Proof {
    let rets = |upto: Origin| returns(f, passes.iter().filter(|p| p.origin <= upto).filter_map(|p| p.ret.as_ref()));
    if !passes.iter().any(|p| p.paired) {
        return Proof::Unpaired;
    }
    // a matched default return pairs nothing, yet it is one of a judged fn's two outcomes
    let shows = |p: &Pass| p.paired || p.ret.as_ref().is_some_and(|r| !r.is_null() && judged(f, Some(r)));
    let mut likely = passes.iter().filter(|p| p.origin < Origin::Unlikely && shows(p)).peekable();
    if likely.peek().is_none() {
        return Proof::OnlyUnlikely;
    }
    if likely.all(|p| p.stood) {
        return Proof::OnlyStandIns;
    }
    if rets(Origin::Unlikely) == Returns::One {
        return Proof::OneReturn;
    }
    if rets(Origin::Recorded) != Returns::One {
        return Proof::Proven { second: None };
    }
    let from = if rets(Origin::Plausible) == Returns::One { Origin::Unlikely } else { Origin::Plausible };
    let label = passes.iter().filter(|p| p.origin == from).find_map(|p| p.tier.clone());
    Proof::Proven { second: Some(label.unwrap_or_else(|| format!("{from:?}"))) }
}

/// A vector's whole proof for a constant fn: its return was recorded and matched, and ours wrote nothing to `this`.
/// A default return (a stub's too) needs some of `this` compared to show that; any other counts unless what ours
/// reported of `this` moved. Call after a pass.
pub fn constant_proven(port: &dyn Port, v: &Vector, obs: &Observed) -> bool {
    if !is_constant(&v.f) {
        return false;
    }
    if v.ret.as_ref().is_some_and(|r| !crate::paired::default(r)) {
        return v.this().is_none_or(|n| kept(port, n, obs));
    }
    let matched = v.ret.is_some() || (v.null_ret && obs.ret.as_ref().is_some_and(Value::is_null));
    matched && v.this().is_some_and(|n| watched(port, v, n, obs))
}

/// Every field ours reported of `this` still holds its entry value (check.rs skips an oracle vector's id-less one).
fn kept(port: &dyn Port, this: &Node, obs: &Observed) -> bool {
    let ours = this.id.map_or(obs.this_node.as_ref(), |id| obs.nodes.get(&id));
    crate::check::compare_fields(port, &this.ty, "this", &this.v, None, ours).is_ok()
}

/// Whether check.rs compares a kept value of `this`. On an oracle vector it skips saves and an id-less `this`.
fn watched(port: &dyn Port, v: &Vector, this: &Node, obs: &Observed) -> bool {
    let shares = |ours: Option<&Map<String, Value>>| ours.is_some_and(|m| m.keys().any(|k| this.v.contains_key(k) && !port.ignored(&this.ty, k)));
    match this.id {
        Some(id) => {
            let save = !v.oracle && this.save.is_some() && obs.saves.contains_key(&id) && v.save_viewer() != Some(id);
            save || shares(obs.nodes.get(&id))
        }
        None => !v.oracle && shares(obs.this_node.as_ref()),
    }
}

/// Whether [`returns`] reads `f`'s returns at all (`ret` = one of them).
pub fn judged(f: &str, ret: Option<&Value>) -> bool {
    !matches!(returns(f, ret), Returns::NotJudged | Returns::Constant)
}

pub fn is_constant(f: &str) -> bool {
    outcomes(f).is_some_and(|(_, v)| v == "constant")
}

/// data/vectors/untrusted.tsv: (fn, src) → the capture's dir below data/vectors.
static UNTRUSTED: LazyLock<HashMap<(&str, &str), &str>> = LazyLock::new(|| {
    let t = include_str!("../../../data/vectors/untrusted.tsv");
    let row = |l: &'static str| match l.split('\t').collect::<Vec<_>>()[..] {
        [dir, f, src, _why] => ((f, src), dir),
        _ => panic!("untrusted.tsv: not dir, fn, src, why: {l}"),
    };
    t.lines().filter(|l| !l.starts_with('#')).map(row).collect()
});

/// `v`'s record is in doubt: it neither proves nor fails its fn.
pub fn untrusted(v: &Vector) -> bool {
    UNTRUSTED.get(&(v.f.as_str(), v.src.as_str())).is_some_and(|d| v.dir.ends_with(d))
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
    fn a_bool_fn_needs_two_different_returns_unless_its_il_has_one() {
        let (t, f, n) = (Value::Bool(true), Value::Bool(false), Value::Null);
        assert_eq!(returns("BasePlayer.IsGod", [&f, &f]), Returns::One);
        assert_eq!(returns("BasePlayer.IsGod", [&f, &n]), Returns::One, "null is no outcome");
        assert_eq!(returns("BasePlayer.IsGod", [&f, &t, &f]), Returns::Two);
        assert_eq!(returns("BasePlayer.IsGod", []), Returns::One);
        assert_eq!(returns("BaseEntity.HasSlot", [&f]), Returns::Constant);
        assert_eq!(returns("Signage.AutoSaveSyncVars", [&t]), Returns::OneValue);
        assert_eq!(returns("BasePlayer.Heal", []), Returns::NotJudged);
        assert_eq!(returns("No.Such", [&t]), Returns::One, "a recorded bool is judged without a row");
        assert_eq!(returns("BradleyAPC+TargetInfo.IsValid", []), returns("BradleyAPC.TargetInfo.IsValid", []));
    }

    #[test]
    fn an_unlikely_state_completes_a_pair_but_proves_nothing_alone() {
        use Origin::{Plausible, Recorded, Unlikely};
        // as paired.rs counts: a false pairs nothing
        let pass = |ret: Option<bool>, origin| Pass { ret: ret.map(Value::Bool), origin, tier: None, paired: ret != Some(false), stood: false };
        let stood = |ret, origin| Pass { stood: true, ..pass(ret, origin) };
        let is = |ps: &[Pass]| proof("BasePlayer.IsGod", ps);
        let second = |s: &str| Proof::Proven { second: Some(s.into()) };
        let (f, t) = (Some(false), Some(true));
        assert_eq!(is(&[pass(f, Recorded), pass(t, Recorded)]), Proof::Proven { second: None });
        assert_eq!(is(&[pass(f, Recorded), pass(t, Unlikely)]), second("Unlikely"));
        assert_eq!(is(&[pass(t, Recorded)]), Proof::OneReturn);
        assert_eq!(is(&[pass(f, Recorded)]), Proof::Unpaired);
        assert_eq!(is(&[pass(f, Plausible), pass(t, Unlikely)]), second("Unlikely"), "no recording ran");
        assert_eq!(is(&[pass(f, Unlikely), pass(t, Unlikely)]), Proof::OnlyUnlikely);
        assert_eq!(is(&[pass(f, Recorded), Pass { tier: Some("Edge".into()), ..pass(t, Unlikely) }]), second("Edge"));
        assert_eq!(is(&[stood(f, Recorded), stood(t, Recorded)]), Proof::OnlyStandIns);
        assert_eq!(is(&[stood(f, Recorded), pass(t, Unlikely)]), Proof::OnlyStandIns, "an unlikely state stands for nothing alone");
        assert_eq!(is(&[pass(f, Recorded), stood(t, Recorded)]), Proof::Proven { second: None }, "one outcome without a stand-in");
        let void = |ps: &[Pass]| proof("BasePlayer.Heal", ps);
        assert_eq!(void(&[pass(None, Unlikely), Pass { paired: false, ..pass(None, Recorded) }]), Proof::OnlyUnlikely);
        assert_eq!(void(&[pass(None, Plausible)]), Proof::Proven { second: None });
    }

    #[test]
    fn untrusted_names_one_captures_vector() {
        let at = |dir: &str, src: &str| {
            let line = format!(r#"{{"fn":"BaseVehicle.MountEligable","ent":1,"src":"{src}","pre":{{}},"post":{{}}}}"#);
            untrusted(&crate::format::parse(&line, std::path::Path::new(dir)).unwrap_or_else(|e| panic!("{e}")))
        };
        assert!(at("/x/data/vectors/server/vehicles-owner", "server-vehicles-owner#606"));
        assert!(!at("/x/data/vectors/server/vehicles-owner", "server-vehicles-owner#607"));
        assert!(!at("/x/data/vectors/server/other", "server-vehicles-owner#606"));
        assert_eq!(UNTRUSTED.len(), include_str!("../../../data/vectors/untrusted.tsv").lines().count() - 1, "one row per vector");
    }

    #[test]
    fn a_leaf_is_under_its_group_only() {
        assert!(under("baseEntity.pos.x", "baseEntity.pos") && under("a.b[].c", "a.b") && under("a.b", "a.b"));
        assert!(!under("baseEntity.position", "baseEntity.pos"));
    }
}
