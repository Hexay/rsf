//! calldiff's printout and `--json`.

use std::collections::HashSet;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::align::{Kind, Paired};
use super::fmt::{call, one_line, val};
use super::load::{Call, path};
use super::pass::{Pick, Summary};
use super::structural::{self, Skip};
use crate::Opts;

pub struct Head {
    pub vanilla: PathBuf,
    pub ours: PathBuf,
    /// Ours wrote trace.fns.json (else comparable = fns both sides recorded).
    pub armed: bool,
    pub fns: usize,
    /// Vanilla fns ours cannot record (not armed / never seen).
    pub unported: Vec<String>,
    pub v_capped: usize,
    /// `fn.field`s left out (`align::Blind`).
    pub blind: Vec<String>,
    /// Where the first divergence's record goes ([`super::stepdiff::record`]).
    pub record: PathBuf,
}

fn chain(calls: &[Call], i: usize) -> String {
    let mut p: Vec<String> = path(calls, i).iter().map(|c| c.f.clone()).collect();
    if p.is_empty() {
        p.push("(top: no probed caller)".into());
    }
    let mut s = p.join(" ← ");
    if !calls[i].stack.is_empty() {
        s += &format!("   stack: {}", calls[i].stack.join(" ← "));
    }
    s
}

/// The frame's calls around `at` on one side, marked: `=` paired, `≠` differs, `-` missing, `+` extra.
fn context(p: &Paired, vanilla: bool, at: usize, n: usize) {
    let (calls, side) = if vanilla { (&p.v.calls, "vanilla") } else { (&p.o.calls, "ours") };
    println!("  {side} frame f={:?}, calls {}..{} of {}:", if vanilla { &p.v.f } else { &p.o.f }, at.saturating_sub(n), (at + n + 1).min(calls.len()), calls.len());
    for (i, c) in calls.iter().enumerate().take(at + n + 1).skip(at.saturating_sub(n)) {
        let pair = p.pairs.iter().find(|x| if vanilla { x.0 == i } else { x.1 == i });
        let mark = match pair {
            Some(x) if !x.2.is_empty() => "≠",
            Some(_) => "=",
            None if vanilla => "-",
            None => "+",
        };
        let here = if i == at { ">" } else { " " };
        println!("   {here}{mark} {}{}", "  ".repeat(c.depth.min(12) as usize), call(c));
    }
}

/// Seconds since the first compared frame.
fn rel(s: &Summary, t: f32) -> f32 {
    t - s.span.map_or(0.0, |x| x.0)
}

fn list(s: &HashSet<String>) -> Vec<String> {
    let mut v: Vec<String> = s.iter().cloned().collect();
    v.sort();
    v
}

/// The divergent fn's sites: ours' `/// port:` lines, vanilla's decompiled method.
fn sites(p: &Paired, k: &Kind, build: Option<&str>) -> (String, Vec<String>, Option<String>) {
    let f = p.fn_of(k).to_owned();
    let (o, v) = (super::site::ours(&f), super::site::vanilla(&f, build));
    (f, o, v)
}

fn head(h: &Head, s: &Summary, skip: &Skip) {
    println!("calldiff: vanilla {} vs ours {}", h.vanilla.display(), h.ours.display());
    let (lo, hi) = s.span.unwrap_or((0.0, 0.0));
    println!(
        "  {} frames (tt {lo:?}..{hi:?}), {} fns compared ({}), calls vanilla {} / ours {}: {} missing, {} extra, {} unequal, {} moved (twin within --shift), {} frames reordered",
        s.frames,
        h.fns,
        if h.armed { "ours' armed" } else { "seen on both sides: no trace.fns.json" },
        s.vcalls,
        s.ocalls,
        s.missing,
        s.extra,
        s.unequal,
        s.moved,
        s.reorders
    );
    let few = |v: &[String], n: usize| v.iter().take(n).cloned().collect::<Vec<_>>().join(", ");
    if !h.unported.is_empty() {
        println!("  vanilla fns ours cannot record ({}, not compared): {}", h.unported.len(), few(&h.unported, 12));
    }
    if !h.blind.is_empty() {
        println!("  fields one side always records null, not compared ({}): {}", h.blind.len(), few(&h.blind, 12));
    }
    if h.v_capped > 0 {
        println!("  WARN vanilla capped {} records: occurrence pairing is unreliable (gen files are uncapped)", h.v_capped);
    }
    if !skip.strays.is_empty() {
        let mut st: Vec<String> = skip.strays.iter().map(|(f, e)| format!("{f} ent={e}")).collect();
        st.sort();
        println!("  ours' hits on entities vanilla never calls them on, not picked (tag before the type check?; {}): {}", st.len(), few(&st, 8));
    }
    if !skip.fns.is_empty() {
        println!("  structural (parting in most frames calling them; not picked, --all to include): {} fns, worst:", skip.fns.len());
        for row in s.rows.iter().filter(|x| skip.fns.contains(&x.f)).take(8) {
            println!("    {:>6} vanilla {:>6} ours, parting {}/{} frames  {}", row.vanilla, row.ours, row.parting, row.frames, row.f);
        }
    }
    if !skip.unreached.is_empty() {
        let mut u: Vec<&structural::Row> = s.rows.iter().filter(|x| skip.unreached.contains(&x.f) && !skip.fns.contains(&x.f)).collect();
        u.sort_by_key(|x| (x.vanilla, x.f.clone()));
        let l: Vec<String> = u.iter().map(|x| format!("{}×{}", x.f, x.vanilla)).collect();
        println!("  never called by ours, not picked (tag gap or inlined; fewest calls first, {}): {}", l.len(), few(&l, 25));
    }
    if !skip.cadence.is_empty() {
        println!("  per-frame fns (counts not compared, values are): {}", list(&skip.cadence).join(", "));
    }
}

/// Prints the report; true when nothing differs.
pub fn print(h: &Head, s: &Summary, skip: &Skip, pick: Option<&Pick>, o: &Opts) -> bool {
    head(h, s, skip);
    let n = o.context;
    let Some(Pick { p, k, rest }) = pick else {
        println!("== no divergent call");
        return true;
    };
    println!("== first divergent call: frame tt={} (+{:.3} s; vanilla f={:?}, ours f={:?})", p.t(), rel(s, p.t()), p.v.f, p.o.f);
    match k {
        Kind::Missing { v } => {
            println!("  MISSING on ours: {}", call(&p.v.calls[*v]));
            println!("  vanilla path: {}", chain(&p.v.calls, *v));
            context(p, true, *v, n);
            let parent = p.v.calls[*v].parent.and_then(|pv| p.pairs.iter().find(|x| x.0 == pv));
            if let Some(&(_, o, _)) = parent {
                println!("  ours' twin of its caller: {}", call(&p.o.calls[o]));
                context(p, false, o, n);
            }
        }
        Kind::Extra { o } => {
            println!("  EXTRA on ours: {}", call(&p.o.calls[*o]));
            println!("  ours path: {}", chain(&p.o.calls, *o));
            context(p, false, *o, n);
        }
        Kind::Unequal { v, o, fields } => {
            println!("  UNEQUAL {} in {}", p.v.calls[*v].f, fields.join(", "));
            println!("  vanilla: {}", call(&p.v.calls[*v]));
            println!("  ours:    {}", call(&p.o.calls[*o]));
            for f in fields.iter().filter(|f| *f != "ent") {
                let (a, b) = (&p.v.calls[*v].v[f.as_str()], &p.o.calls[*o].v[f.as_str()]);
                println!("    {f}: vanilla {} | ours {}", val(a), val(b));
            }
            println!("  vanilla path: {}", chain(&p.v.calls, *v));
            println!("  ours path:    {}", chain(&p.o.calls, *o));
            context(p, true, *v, n);
            context(p, false, *o, n);
        }
    }
    let (f, ours, vanilla) = sites(p, k, o.build.as_deref());
    println!("== {f}");
    println!("  ours' port site: {}", if ours.is_empty() { "(no `/// port:` line)".to_owned() } else { ours.join(", ") });
    println!("  vanilla: {}", vanilla.unwrap_or_else(|| "(not in out/decomp: `task rsre -- snapshot`, or `rsre show <build> <fn>`)".into()));
    super::stepdiff::lines(&h.vanilla, p, k).iter().for_each(|l| println!("{l}"));
    println!("  record: {}", h.record.display());
    let others: Vec<Kind> = p.diffs(skip).into_iter().filter(|x| x != k).collect();
    if !others.is_empty() {
        println!("== the frame's other divergences ({}):", others.len());
        others.iter().take(12).for_each(|x| println!("  {}", one_line(p, x)));
    }
    if !rest.is_empty() {
        println!("== next frames' first divergences");
        rest.iter().for_each(|(t, l)| println!("  tt={t} (+{:.3}) {l}", rel(s, *t)));
    }
    if let Some((vt, vc, ot, oc)) = &s.first_moved {
        println!("== first moved call (not counted): vanilla tt={vt} {} | ours tt={ot} {}", call(vc), call(oc));
    }
    if let Some((t, v, f, o)) = &s.first_reorder {
        println!("== first reorder (not counted): tt={t} vanilla #{v} {f} ran before ours' #{o} on ours");
    }
    false
}

pub fn json(h: &Head, s: &Summary, skip: &Skip, pick: Option<&Pick>, o: &Opts) -> Value {
    let c = |c: &Call| json!({"fn": c.f, "ent": c.ent, "user": c.user, "v": c.v, "path": c.stack});
    let first = pick.map(|Pick { p, k, .. }| {
        let (kind, v, oc) = match k {
            Kind::Missing { v } => ("missing", Some(c(&p.v.calls[*v])), None),
            Kind::Extra { o } => ("extra", None, Some(c(&p.o.calls[*o]))),
            Kind::Unequal { v, o, .. } => ("unequal", Some(c(&p.v.calls[*v])), Some(c(&p.o.calls[*o]))),
        };
        let fields = if let Kind::Unequal { fields, .. } = k { fields.clone() } else { Vec::new() };
        let (_, ours, vanilla) = sites(p, k, o.build.as_deref());
        json!({"tt": p.t(), "vanilla_f": p.v.f, "ours_f": p.o.f, "kind": kind, "vanilla": v, "ours": oc, "fields": fields, "port_sites": ours, "decomp": vanilla, "stepdiff_input": super::stepdiff::input(&h.vanilla, p, k)})
    });
    json!({"frames": s.frames, "moved": s.moved, "reorders": s.reorders, "structural": list(&skip.fns), "unreached": list(&skip.unreached), "per_frame": list(&skip.cadence), "first": first})
}
