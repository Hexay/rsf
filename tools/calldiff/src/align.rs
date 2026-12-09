//! Pairs vanilla's and ours' calls frame by frame and finds the first divergent one.
//!
//! Frames pair on vanilla's frame `Time.time` (ours' steps folded onto it, `load::fold`). Within
//! a frame calls pair by (fn, ent through the idmap) in occurrence order, first under the
//! same caller fn, then anywhere, then by fn alone (`ent` then differs; [`pair`]). A missing call with an
//! extra twin within `--shift` seconds is `moved` (ours handles packets on its own step grid),
//! reported apart. Pairs whose order differs from vanilla's count as reorders: reported, never
//! the divergence.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::load::{Call, Frame, Side};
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

/// A time shift: vanilla's call in frame `vf`, ours' twin in `of`.
pub struct Moved {
    pub vf: usize,
    pub v: usize,
    pub of: usize,
    pub o: usize,
}

pub struct Aligned {
    pub frames: Vec<Paired>,
    pub moved: Vec<Moved>,
    /// Frames whose paired calls ran in another order than vanilla's: (frame, vanilla idx, ours idx) of the first.
    pub reorders: Vec<(usize, usize, usize)>,
    /// `fn.field`s left out ([`blind`]).
    pub blind: Vec<String>,
    pub strays: HashSet<(String, u64)>,
}

/// Both sides' frames by key (`o` already [`super::load::fold`]ed onto vanilla's), over the span
/// both cover, keeping only `fns`.
pub fn frames(mut v: Side, o: Side, fns: &HashSet<String>) -> Vec<(u32, Frame, Frame)> {
    let keep = |fr: &mut Frame| {
        let gone: Vec<bool> = fr.calls.iter().map(|c| !fns.contains(&c.f)).collect();
        super::load::remove(&mut fr.calls, &gone);
    };
    let mut ours: BTreeMap<u32, Frame> = o.frames;
    let t = |k: &u32| f32::from_bits(*k);
    let lo = v.frames.keys().next().map(t).unwrap_or(f32::INFINITY).max(ours.keys().next().map(t).unwrap_or(f32::INFINITY));
    let hi = v.frames.keys().last().map(t).unwrap_or(f32::NEG_INFINITY).min(ours.keys().last().map(t).unwrap_or(f32::NEG_INFINITY));
    let mut keys: Vec<u32> = v.frames.keys().chain(ours.keys()).copied().filter(|k| (lo..=hi).contains(&t(k))).collect();
    keys.sort_by(|a, b| t(a).total_cmp(&t(b)));
    keys.dedup();
    keys.into_iter()
        .map(|k| {
            let mut vf = v.frames.remove(&k).unwrap_or_default();
            let mut of = ours.remove(&k).unwrap_or_default();
            keep(&mut vf);
            keep(&mut of);
            (k, vf, of)
        })
        .collect()
}

/// (fn, field)s one side records null in every call of the fn: a value that side cannot
/// write (vanilla: a non-simple return such as an `ItemContainer`), never compared.
pub type Blind = HashSet<(String, String)>;

pub fn blind(frames: &[(u32, Frame, Frame)]) -> Blind {
    let mut out = Blind::new();
    for side in [0, 1] {
        let mut seen: HashMap<(&str, &str), bool> = HashMap::new();
        for (_, v, o) in frames {
            for c in if side == 0 { &v.calls } else { &o.calls } {
                for (k, x) in &c.v {
                    *seen.entry((c.f.as_str(), k.as_str())).or_insert(true) &= x.is_null();
                }
            }
        }
        out.extend(seen.into_iter().filter(|e| e.1).map(|((f, k), _)| (f.to_owned(), k.to_owned())));
    }
    out
}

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

fn pair(tt: u32, v: Frame, o: Frame, ids: Ids, blind: &Blind) -> Paired {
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

fn key(c: &Call, ids: Option<Ids>) -> (String, Option<u64>) {
    (c.f.clone(), ids.map_or(c.this(), |ids| c.this().and_then(ids).or(c.this())))
}

/// Missing calls with an extra twin one frame either side: taken out of both lists.
fn moves(fr: &mut [Paired], ids: Ids, shift: f32) -> Vec<Moved> {
    let t = |p: &Paired| f32::from_bits(p.tt);
    let mut out = Vec::new();
    for vf in 0..fr.len() {
        let mut k = 0;
        while k < fr[vf].missing.len() {
            let v = fr[vf].missing[k];
            let want = key(&fr[vf].v.calls[v], Some(ids));
            let at = t(&fr[vf]);
            let lo = fr.partition_point(|p| t(p) < at - shift);
            let hi = fr.partition_point(|p| t(p) <= at + shift);
            let mut near: Vec<usize> = (lo..hi).filter(|&of| of != vf).collect();
            near.sort_by(|&a, &b| (t(&fr[a]) - at).abs().total_cmp(&(t(&fr[b]) - at).abs()));
            let twin = near.into_iter().find_map(|of| {
                let p = fr[of].extra.iter().position(|&o| {
                    let (f, e) = key(&fr[of].o.calls[o], None);
                    f == want.0 && (e.is_none() || e == want.1)
                })?;
                Some((of, p))
            });
            match twin {
                Some((of, p)) => {
                    let o = fr[of].extra.remove(p);
                    fr[vf].missing.remove(k);
                    out.push(Moved { vf, v, of, o });
                }
                None => k += 1,
            }
        }
    }
    out
}

fn reorder(p: &Paired) -> Option<(usize, usize)> {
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

pub fn align(frames: Vec<(u32, Frame, Frame)>, ids: Ids, shift: f32) -> Aligned {
    let blind = blind(&frames);
    let mut fr: Vec<Paired> = frames.into_iter().map(|(tt, v, o)| pair(tt, v, o, ids, &blind)).collect();
    let moved = moves(&mut fr, ids, shift);
    let reorders = fr.iter().enumerate().filter_map(|(k, p)| reorder(p).map(|(v, o)| (k, v, o))).collect();
    let mut blind: Vec<String> = blind.into_iter().map(|(f, k)| format!("{f}.{k}")).collect();
    blind.sort();
    let strays = super::structural::strays(&fr, ids);
    Aligned { frames: fr, moved, reorders, blind, strays }
}

impl Paired {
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
