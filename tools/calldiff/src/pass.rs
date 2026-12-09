//! The streamed passes after [`super::scan`]: pass 2 tallies every frame ([`Summary`]); pass 3
//! re-reads only up to the first divergence past `--from` and the next frames' ([`Pick`]).

use std::collections::HashSet;

use super::align::{Blind, Ids, Kind, Paired, reorder};
use super::stream::Source;
use super::structural::{Row, Skip, Tally};
use super::window::{FirstMoved, Window};

pub struct Ctx<'a> {
    pub ids: Ids<'a>,
    pub blind: &'a Blind,
    pub shift: f32,
    /// The keys both sides cover.
    pub span: (f32, f32),
}

#[derive(Default)]
pub struct Summary {
    pub frames: usize,
    pub span: Option<(f32, f32)>,
    pub vcalls: usize,
    pub ocalls: usize,
    pub missing: usize,
    pub extra: usize,
    pub unequal: usize,
    pub moved: usize,
    pub first_moved: Option<FirstMoved>,
    pub reorders: usize,
    /// tt, vanilla idx and fn, ours idx.
    pub first_reorder: Option<(f32, usize, String, usize)>,
    pub rows: Vec<Row>,
    pub strays: HashSet<(String, u64)>,
}

pub struct Pick {
    pub p: Paired,
    pub k: Kind,
    /// The next frames' first divergences: (tt, line).
    pub rest: Vec<(f32, String)>,
}

/// Feeds each paired, moved frame inside the span to `f` until it returns false.
fn each(src: &mut dyn Source, cx: &Ctx, mut f: impl FnMut(Paired) -> bool) -> Result<(usize, Option<FirstMoved>), String> {
    let mut w = Window::new(cx.ids, cx.blind, cx.shift);
    while let Some((k, v, o)) = src.next_frame()? {
        let t = f32::from_bits(k);
        if t > cx.span.1 {
            break;
        }
        if t < cx.span.0 {
            continue;
        }
        for p in w.push(k, v, o) {
            if !f(p) {
                return Ok((w.moved, w.first_moved));
            }
        }
    }
    for p in w.finish() {
        if !f(p) {
            break;
        }
    }
    Ok((w.moved, w.first_moved))
}

pub fn summarize(src: &mut dyn Source, cx: &Ctx) -> Result<Summary, String> {
    let mut s = Summary::default();
    let mut tally = Tally::default();
    (s.moved, s.first_moved) = each(src, cx, |p| {
        s.frames += 1;
        s.span = Some(s.span.map_or((p.t(), p.t()), |(lo, _)| (lo, p.t())));
        s.vcalls += p.v.calls.len();
        s.ocalls += p.o.calls.len();
        s.missing += p.missing.len();
        s.extra += p.extra.len();
        s.unequal += p.pairs.iter().filter(|x| !x.2.is_empty()).count();
        if let Some((v, o)) = reorder(&p) {
            s.reorders += 1;
            s.first_reorder.get_or_insert_with(|| (p.t(), v, p.v.calls[v].f.clone(), o));
        }
        tally.add(&p, cx.ids);
        true
    })?;
    (s.rows, s.strays) = tally.finish();
    Ok(s)
}

/// The first frame from `from` seconds past the first compared one with a divergence `skip`
/// keeps, and up to `next` later frames' first divergences.
pub fn pick(src: &mut dyn Source, cx: &Ctx, skip: &Skip, from: f32, next: usize) -> Result<Option<Pick>, String> {
    let mut cut = None;
    let mut out: Option<Pick> = None;
    each(src, cx, |p| {
        if p.t() < *cut.get_or_insert(p.t() + from) {
            return true;
        }
        let Some(k) = p.first(skip) else { return true };
        if let Some(pk) = &mut out {
            pk.rest.push((p.t(), super::fmt::one_line(&p, &k)));
            return pk.rest.len() < next;
        }
        out = Some(Pick { p, k, rest: Vec::new() });
        next > 0
    })?;
    Ok(out)
}
