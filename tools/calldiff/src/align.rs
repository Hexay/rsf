//! Pairs vanilla's and ours' calls in one frame and finds its first divergent one.
//!
//! Frames pair on vanilla's frame `Time.time` (ours' steps folded onto it, `load::fold_key`).
//! Within a frame calls pair by (fn, ent through the idmap) in occurrence order, first under the
//! same caller fn, then anywhere, then by fn alone (`ent` then differs; [`pair`]). Moves across
//! frames: [`super::window`]. Pairs whose order differs from vanilla's count as reorders:
//! reported, never the divergence.

use std::collections::{HashMap, HashSet};

use super::load::{Call, Frame};
use super::structural::Skip;

pub type Ids<'a> = &'a dyn Fn(u64) -> Option<u64>;

/// Vanilla's frame and ours' calls folded onto it (either may be empty).
pub struct Paired {
    pub tt: u32,
    pub v: Frame,
    pub o: Frame,
    /// (vanilla idx, ours idx, differing fields)
    pub pairs: Vec<(usize, usize, Vec<String>)>,
    pub missing: Vec<usize>,
    pub extra: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Missing { v: usize },
    Extra { o: usize },
    Unequal { v: usize, o: usize, fields: Vec<String> },
}

/// (fn, field)s one side records null in every call of the fn: a value that side cannot
/// write (vanilla: a non-simple return such as an `ItemContainer`), never compared ([`super::scan`]).
pub type Blind = HashSet<(String, String)>;

/// The fields both recorded that differ; `ent` when both name one and they differ.
pub fn fields(v: &Call, o: &Call, ids: Ids, blind: &Blind) -> Vec<String> {
    let mut out: Vec<String> = v
        .v
        .iter()
        .filter(|(k, a)| !blind.contains(&(v.f.clone(), (*k).clone())) && o.v.get(*k).is_some_and(|b| comparable(a, b) && !crate::same(a, b, ids)))
        .map(|(k, _)| k.clone())
        .collect();
    if let (Some(a), Some(b)) = (v.this(), o.this())
        && ids(a) != Some(b)
    {
        out.insert(0, "ent".into());
    }
    out
}

/// Not two shapes of one value: vanilla's Quaternion `[x,y,z,w]` against ours' euler `[x,y,z]`.
fn comparable(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    match (a.as_array(), b.as_array()) {
        (Some(x), Some(y)) => x.len() == y.len(),
        _ => true,
    }
}

pub fn pair(tt: u32, v: Frame, o: Frame, ids: Ids, blind: &Blind) -> Paired {
    let mut used = vec![false; o.calls.len()];
    let mut matched: Vec<Option<usize>> = vec![None; v.calls.len()];
    let caller = |calls: &[Call], i: usize| calls[i].parent.map(|p| calls[p].f.clone());
    // (fn, ent) under the same caller fn, fn under it, (fn, ent) anywhere, fn alone; ours' loose
    // `ent` (first Entity param) counts here, it is usually `this`; not `user`: ours' `#[hit]`
    // records often cannot tell it
    for pass in 0..4 {
        let k = |calls: &[Call], i: usize, ent: Option<u64>| {
            let c = &calls[i];
            match pass {
                0 => (c.f.clone(), ent, caller(calls, i)),
                1 => (c.f.clone(), None, caller(calls, i)),
                2 => (c.f.clone(), ent, None),
                _ => (c.f.clone(), None, None),
            }
        };
        let mut queues: HashMap<_, Vec<usize>> = HashMap::new();
        for j in (0..o.calls.len()).rev().filter(|j| !used[*j]) {
            queues.entry(k(&o.calls, j, o.calls[j].ent)).or_default().push(j);
        }
        for (i, m) in matched.iter_mut().enumerate() {
            if m.is_some() {
                continue;
            }
            let ent = v.calls[i].ent.and_then(ids).or(v.calls[i].ent);
            if let Some(j) = queues.get_mut(&k(&v.calls, i, ent)).and_then(Vec::pop) {
                *m = Some(j);
                used[j] = true;
            }
        }
    }
    let pairs = matched.iter().enumerate().filter_map(|(i, j)| j.map(|j| (i, j, fields(&v.calls[i], &o.calls[j], ids, blind)))).collect();
    let missing = (0..v.calls.len()).filter(|i| matched[*i].is_none()).collect();
    let extra = (0..o.calls.len()).filter(|j| !used[*j]).collect();
    Paired { tt, v, o, pairs, missing, extra }
}

pub fn key(c: &Call, ids: Option<Ids>) -> (String, Option<u64>) {
    (c.f.clone(), ids.map_or(c.this(), |ids| c.this().and_then(ids).or(c.this())))
}

/// The first pair whose order differs from vanilla's: (vanilla idx, ours idx).
pub fn reorder(p: &Paired) -> Option<(usize, usize)> {
    let mut sorted: Vec<&(usize, usize, Vec<String>)> = p.pairs.iter().collect();
    sorted.sort_by_key(|x| x.0);
    let mut hi = None;
    for &&(v, o, _) in &sorted {
        if hi.is_some_and(|h| o < h) {
            return Some((v, o));
        }
        hi = Some(hi.map_or(o, |h: usize| h.max(o)));
    }
    None
}

impl Paired {
    pub fn t(&self) -> f32 {
        f32::from_bits(self.tt)
    }

    /// This frame's divergences, earliest (in vanilla's call order) first: an extra call sorts
    /// right after the vanilla partner of ours' latest paired call before it.
    /// Without what `skip` leaves out.
    pub fn diffs(&self, skip: &Skip) -> Vec<Kind> {
        let mut out = self.all_diffs();
        out.retain(|k| {
            let f = self.fn_of(k);
            let stray = matches!(k, Kind::Extra { o } if self.o.calls[*o].ent.is_some_and(|e| skip.strays.contains(&(f.to_owned(), e))));
            !skip.leaves_out(f) && (matches!(k, Kind::Unequal { .. }) || !skip.cadence.contains(f)) && !self.hollow(k) && !stray
        });
        out
    }

    /// A missing or extra call whose callees all paired: the other side did the work under
    /// another tag (a wrapper ours folds in, or one it splits out), so not a divergence.
    fn hollow(&self, k: &Kind) -> bool {
        let (calls, at, paired): (&[Call], usize, HashSet<usize>) = match k {
            Kind::Missing { v } => (&self.v.calls, *v, self.pairs.iter().map(|p| p.0).collect()),
            Kind::Extra { o } => (&self.o.calls, *o, self.pairs.iter().map(|p| p.1).collect()),
            Kind::Unequal { .. } => return false,
        };
        let mut kids = (0..calls.len()).filter(|&i| calls[i].parent == Some(at)).peekable();
        kids.peek().is_some() && kids.all(|i| paired.contains(&i))
    }

    pub fn fn_of(&self, k: &Kind) -> &str {
        match k {
            Kind::Missing { v } | Kind::Unequal { v, .. } => &self.v.calls[*v].f,
            Kind::Extra { o } => &self.o.calls[*o].f,
        }
    }

    fn all_diffs(&self) -> Vec<Kind> {
        let partner: HashMap<usize, usize> = self.pairs.iter().map(|&(v, o, _)| (o, v)).collect();
        let mut out: Vec<(f64, Kind)> = Vec::new();
        out.extend(self.missing.iter().map(|&v| (v as f64, Kind::Missing { v })));
        out.extend(self.pairs.iter().filter(|p| !p.2.is_empty()).map(|(v, o, f)| (*v as f64, Kind::Unequal { v: *v, o: *o, fields: f.clone() })));
        for &o in &self.extra {
            let before = (0..o).rev().find_map(|j| partner.get(&j)).map_or(-0.5, |&v| v as f64 + 0.5);
            out.push((before, Kind::Extra { o }));
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.into_iter().map(|x| x.1).collect()
    }

    /// The first divergence; a call that differs only in `ret` gives way to the first
    /// divergence inside it (its cause), repeatedly.
    pub fn first(&self, skip: &Skip) -> Option<Kind> {
        let all = self.diffs(skip);
        let mut cur = all.first()?.clone();
        loop {
            let Kind::Unequal { v, o, fields } = &cur else { return Some(cur) };
            if fields.iter().any(|f| f != "ret") {
                return Some(cur);
            }
            let inside = |k: &Kind| match k {
                Kind::Missing { v: x } | Kind::Unequal { v: x, .. } if x != v => super::load::path(&self.v.calls, *x).iter().any(|c| c.seq == self.v.calls[*v].seq),
                Kind::Extra { o: x } => super::load::path(&self.o.calls, *x).iter().any(|c| c.seq == self.o.calls[*o].seq),
                _ => false,
            };
            match all.iter().find(|k| inside(k)) {
                Some(k) => cur = k.clone(),
                None => return Some(cur),
            }
        }
    }
}
