//! How likely a vector's entry state is, judged against the recordings: the one rule for the batch's altered inputs
//! and the generator's states (docs/oracle/BATCH.md § Tiers).

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::format::Vector;
use crate::reads::{self, Kind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// As a capture wrote it.
    Recorded,
    /// Play can be expected to reach it: a mismatch fails the fn.
    Plausible,
    /// Completes a pair of outcomes but is no evidence alone; a mismatch is listed, not failed.
    Unlikely,
}

/// A made state's verdict, written on its vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tier {
    pub origin: Origin,
    /// Fields the fn can read that differ from the nearest recorded state.
    pub differs: usize,
    /// Vanilla ran with an entity the recording has only the net id of (tools/mono-oracle standins.rs).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stood: bool,
}

/// `v`'s origin; None: a made state nobody judged, which is no evidence either way.
pub fn origin(v: &Vector) -> Option<Origin> {
    let parts: Vec<_> = v.dir.components().map(|c| c.as_os_str()).collect();
    let made = v.oracle || v.tier.is_some() || parts.windows(2).any(|w| w[0] == "out" && w[1] == "gen");
    v.judged.map(|t| t.origin).or((!made).then_some(Origin::Recorded))
}

/// `Type.path` of each value the fn can read that the old tap lost ([`crate::lost`]): not a recorded state there,
/// unless a member of it was recorded by name.
pub fn lost(v: &Vector) -> Vec<String> {
    v.lost.iter().filter(|l| !l.parts && reads::can(v, &l.key)).map(|l| format!("{}.{}", l.on, l.key)).collect()
}

/// A node's fields, the statics or the args.
struct Object<'a> {
    /// As data/vectors/enum-paths.tsv names it: the node's type, `static` or `arg:<fn>`.
    owner: String,
    v: &'a Map<String, Value>,
}

fn objects(v: &Vector) -> impl Iterator<Item = Object<'_>> {
    let nodes = v.pre.nodes.iter().map(|n| Object { owner: n.ty.clone(), v: &n.v });
    nodes.chain([Object { owner: "static".into(), v: &v.pre.s }, Object { owner: format!("arg:{}", v.f.replace('+', ".")), v: &v.args }])
}

/// A value as compared between recordings: a net id of the vector's own graph stands for that node's type.
fn same(v: &Vector, x: &Value) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match x.as_u64().filter(|i| *i > 1).and_then(|i| v.pre.node(i)) {
        Some(n) => ("node", &n.ty).hash(&mut h),
        None => x.to_string().hash(&mut h),
    }
    h.finish()
}

type Fields = HashMap<String, (u64, Value)>;

/// The recordings states are judged against.
#[derive(Default)]
pub struct Corpus {
    /// Each recorded object by owner, and the fn whose vector holds it.
    states: HashMap<String, Vec<(String, Fields)>>,
    /// owner → path and value → its `states`.
    holding: HashMap<String, HashMap<(String, u64), HashSet<usize>>>,
}

struct Diff<'a> {
    owner: &'a str,
    object: usize,
    path: &'a str,
    old: Option<&'a Value>,
    new: &'a Value,
    hash: u64,
}

impl Corpus {
    /// Adds `v` if it is a trusted recording.
    pub fn add(&mut self, v: &Vector) {
        if origin(v) != Some(Origin::Recorded) || v.judged.is_some() || crate::evidence::untrusted(v) {
            return;
        }
        for o in objects(v).filter(|o| !o.v.is_empty()) {
            let fields: Fields = o.v.iter().map(|(k, x)| (k.clone(), (same(v, x), x.clone()))).collect();
            let states = self.states.entry(o.owner.clone()).or_default();
            let holding = self.holding.entry(o.owner).or_default();
            fields.iter().for_each(|(k, (h, _))| _ = holding.entry((k.clone(), *h)).or_default().insert(states.len()));
            states.push((v.f.clone(), fields));
        }
    }

    /// `v`'s tier. Its `tier` (the generator's own label) can only lower it, but for one flipped flag.
    pub fn judge(&self, v: &Vector) -> Result<Tier, String> {
        let made_up = match v.tier.as_deref() {
            None | Some("Seen" | "Range") => false,
            Some("Edge" | "Guess") => true,
            Some(t) => return Err(format!("{}: unknown tier {t}", v.src)),
        };
        let objects: Vec<Object> = objects(v).collect();
        let diffs: Vec<Diff> = objects.iter().enumerate().flat_map(|(i, o)| self.nearest(v, o, i)).collect();
        let lost = lost(v).len();
        let likely = lost == 0
            && match &diffs[..] {
                [d] if flipped(d) => true,
                _ if made_up => false,
                [] => true,
                [d] => defined(d) || self.holding(d).is_some(),
                ds => self.together(ds),
            };
        Ok(Tier { origin: if likely { Origin::Plausible } else { Origin::Unlikely }, differs: diffs.len() + lost, stood: false })
    }

    /// Where `o`'s fields the fn can read differ from the recorded object nearest to it: one in this fn's recordings,
    /// else any of its kind.
    fn nearest<'a>(&'a self, v: &Vector, o: &'a Object, object: usize) -> Vec<Diff<'a>> {
        let counts = |k: &str| o.owner.starts_with("arg:") || reads::can(v, k);
        let fields: Vec<(&String, &Value, u64)> = o.v.iter().filter(|(k, _)| counts(k)).map(|(k, x)| (k, x, same(v, x))).collect();
        let all = self.states.get(&o.owner).map_or(&[][..], Vec::as_slice);
        let own = all.iter().any(|(f, _)| *f == v.f);
        let mut best: Option<(&Fields, usize)> = None;
        for (_, s) in all.iter().filter(|(f, _)| !own || *f == v.f) {
            let cap = best.map_or(usize::MAX, |(_, n)| n);
            let n = fields.iter().filter(|(k, _, h)| s.get(*k).is_none_or(|(g, _)| g != h)).take(cap).count();
            if n < cap {
                best = Some((s, n));
            }
        }
        let old = |k: &String| best.and_then(|(s, _)| s.get(k));
        let differs = fields.into_iter().filter(|(k, _, h)| old(k).is_none_or(|(g, _)| g != h));
        differs.map(|(path, new, hash)| Diff { owner: &o.owner, object, path, old: old(path).map(|(_, x)| x), new, hash }).collect()
    }

    fn holding(&self, d: &Diff) -> Option<&HashSet<usize>> {
        self.holding.get(d.owner)?.get(&(d.path.to_owned(), d.hash))
    }

    /// One recorded object holds every changed value at once.
    fn together(&self, ds: &[Diff]) -> bool {
        if ds.iter().any(|d| d.object != ds[0].object) {
            return false;
        }
        let Some(mut sets) = ds.iter().map(|d| self.holding(d)).collect::<Option<Vec<_>>>() else { return false };
        sets.sort_by_key(|s| s.len());
        sets[0].iter().any(|i| sets.iter().all(|s| s.contains(i)))
    }
}

fn flipped(d: &Diff) -> bool {
    match (d.old, d.new, reads::kind(d.owner, d.path)) {
        (Some(Value::Bool(a)), Value::Bool(b), _) => a != b,
        (Some(a), b, Some(Kind::Flags(mask))) => {
            let bits = |x: &Value| x.as_i64().map(|i| i as u64).or_else(|| x.as_u64());
            // an int enum's bit 31 is its sign, so it changes the upper half too
            let diff = bits(a).zip(bits(b)).map(|(a, b)| if a ^ b == i32::MIN as i64 as u64 { 1 << 31 } else { a ^ b });
            diff.is_some_and(|d: u64| d.is_power_of_two() && d & mask != 0)
        }
        _ => false,
    }
}

fn defined(d: &Diff) -> bool {
    matches!(reads::kind(d.owner, d.path), Some(Kind::Values(vs)) if d.new.as_i64().is_some_and(|x| vs.contains(&x)))
}
