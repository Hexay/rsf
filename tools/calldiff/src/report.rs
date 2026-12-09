//! calldiff's printout and `--json`.

use std::collections::HashSet;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::align::{Aligned, Kind, Paired};
use super::load::{Call, path};
use super::structural;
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
}

/// A probe value for reading: f32/f64 hex bits as numbers.
fn val(v: &Value) -> String {
    match v {
        Value::String(s) if s.starts_with("0x") && s.len() == 10 => u32::from_str_radix(&s[2..], 16).map_or(s.clone(), |b| format!("{}", f32::from_bits(b))),
        Value::String(s) if s.starts_with("0x") && s.len() == 18 => u64::from_str_radix(&s[2..], 16).map_or(s.clone(), |b| format!("{}", f64::from_bits(b))),
        Value::Array(a) => format!("[{}]", a.iter().map(val).collect::<Vec<_>>().join(",")),
        v => v.to_string(),
    }
}

pub fn call(c: &Call) -> String {
    let mut s = c.f.clone();
    if let Some(e) = c.ent {
        s += &format!(" ent={e}");
    }
    if let Some(u) = c.user {
        s += &format!(" user={u}");
    }
    for (k, v) in &c.v {
        s += &format!(" {k}={}", val(v));
    }
    s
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

fn tt(p: &Paired) -> f32 {
    f32::from_bits(p.tt)
}

fn one_line(p: &Paired, k: &Kind) -> String {
    match k {
        Kind::Missing { v } => format!("missing on ours: {}", call(&p.v.calls[*v])),
        Kind::Extra { o } => format!("extra on ours: {}", call(&p.o.calls[*o])),
        Kind::Unequal { v, fields, .. } => format!("{} differs in {}", p.v.calls[*v].f, fields.join(",")),
    }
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

/// Prints the report; true when nothing differs.
/// The frames the pick looks at: from `--from` seconds past the first compared frame.
fn picked<'a>(r: &'a Aligned, o: &Opts) -> impl Iterator<Item = &'a Paired> {
    let cut = r.frames.first().map_or(0.0, |p| tt(p) + o.from);
    r.frames.iter().filter(move |p| tt(p) >= cut)
}

/// Window-relative seconds of `p` (since the first compared frame).
fn rel(r: &Aligned, p: &Paired) -> f32 {
    tt(p) - r.frames.first().map_or(0.0, tt)
}

pub fn print(h: &Head, r: &Aligned, o: &Opts) -> bool {
    let (n, next, all) = (o.context, o.next, o.all);
    let (vc, oc): (usize, usize) = r.frames.iter().fold((0, 0), |a, p| (a.0 + p.v.calls.len(), a.1 + p.o.calls.len()));
    let count = |f: fn(&Paired) -> usize| r.frames.iter().map(f).sum::<usize>();
    let (miss, extra, uneq) = (count(|p| p.missing.len()), count(|p| p.extra.len()), count(|p| p.pairs.iter().filter(|x| !x.2.is_empty()).count()));
    println!("calldiff: vanilla {} vs ours {}", h.vanilla.display(), h.ours.display());
    let span = (r.frames.first().map(tt), r.frames.last().map(tt));
    println!(
        "  {} frames (tt {:?}..{:?}), {} fns compared ({}), calls vanilla {vc} / ours {oc}: {miss} missing, {extra} extra, {uneq} unequal, {} moved (twin within --shift), {} frames reordered",
        r.frames.len(),
        span.0.unwrap_or(0.0),
        span.1.unwrap_or(0.0),
        h.fns,
        if h.armed { "ours' armed" } else { "seen on both sides: no trace.fns.json" },
        r.moved.len(),
        r.reorders.len()
    );
    if !h.unported.is_empty() {
        println!("  vanilla fns ours cannot record ({}, not compared): {}", h.unported.len(), h.unported.iter().take(12).cloned().collect::<Vec<_>>().join(", "));
    }
    if !r.blind.is_empty() {
        println!("  fields one side always records null, not compared ({}): {}", r.blind.len(), r.blind.iter().take(12).cloned().collect::<Vec<_>>().join(", "));
    }
    if h.v_capped > 0 {
        println!("  WARN vanilla capped {} records: occurrence pairing is unreliable (gen files are uncapped)", h.v_capped);
    }
    let rows = structural::rows(&r.frames);
    let skip = structural::skip(&rows, r, all);
    if !skip.strays.is_empty() {
        let mut s: Vec<String> = skip.strays.iter().map(|(f, e)| format!("{f} ent={e}")).collect();
        s.sort();
        println!("  ours' hits on entities vanilla never calls them on, not picked (tag before the type check?; {}): {}", s.len(), s.iter().take(8).cloned().collect::<Vec<_>>().join(", "));
    }
    if !skip.fns.is_empty() {
        println!("  structural (parting in most frames calling them; not picked, --all to include): {} fns, worst:", skip.fns.len());
        for row in rows.iter().filter(|x| skip.fns.contains(&x.f)).take(8) {
            println!("    {:>6} vanilla {:>6} ours, parting {}/{} frames  {}", row.vanilla, row.ours, row.parting, row.frames, row.f);
        }
    }
    if !skip.unreached.is_empty() {
        let mut u: Vec<&structural::Row> = rows.iter().filter(|x| skip.unreached.contains(&x.f) && !skip.fns.contains(&x.f)).collect();
        u.sort_by_key(|x| (x.vanilla, x.f.clone()));
        let list: Vec<String> = u.iter().map(|x| format!("{}×{}", x.f, x.vanilla)).collect();
        println!("  never called by ours, not picked (tag gap or inlined; fewest calls first, {}): {}", list.len(), list.iter().take(25).cloned().collect::<Vec<_>>().join(", "));
    }
    if !skip.cadence.is_empty() {
        let mut c: Vec<&String> = skip.cadence.iter().collect();
        c.sort();
        println!("  per-frame fns (counts not compared, values are): {}", c.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
    }
    let mut firsts = picked(r, o).filter_map(|p| p.first(&skip).map(|k| (p, k)));
    let Some((p, k)) = firsts.next() else {
        println!("== no divergent call");
        return true;
    };
    println!("== first divergent call: frame tt={} (+{:.3} s; vanilla f={:?}, ours f={:?})", tt(p), rel(r, p), p.v.f, p.o.f);
    match &k {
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
    let others: Vec<Kind> = p.diffs(&skip).into_iter().filter(|x| *x != k).collect();
    if !others.is_empty() {
        println!("== the frame's other divergences ({}):", others.len());
        others.iter().take(12).for_each(|x| println!("  {}", one_line(p, x)));
    }
    let rest: Vec<String> = firsts.take(next).map(|(p, k)| format!("  tt={} (+{:.3}) {}", tt(p), rel(r, p), one_line(p, &k))).collect();
    if !rest.is_empty() {
        println!("== next frames' first divergences");
        rest.iter().for_each(|l| println!("{l}"));
    }
    if let Some(m) = r.moved.first() {
        let (a, b) = (&r.frames[m.vf], &r.frames[m.of]);
        println!("== first moved call (not counted): vanilla tt={} {} | ours tt={} {}", tt(a), call(&a.v.calls[m.v]), tt(b), call(&b.o.calls[m.o]));
    }
    if let Some(&(f, v, o)) = r.reorders.first() {
        let p = &r.frames[f];
        println!("== first reorder (not counted): tt={} vanilla #{v} {} ran before ours' #{o} on ours", tt(p), p.v.calls[v].f);
    }
    false
}

pub fn json(r: &Aligned, o: &Opts) -> Value {
    let rows = structural::rows(&r.frames);
    let skip = structural::skip(&rows, r, o.all);
    let c = |c: &Call| json!({"fn": c.f, "ent": c.ent, "user": c.user, "v": c.v, "path": c.stack});
    let first = picked(r, o).find_map(|p| {
        let k = p.first(&skip)?;
        let (kind, v, o) = match &k {
            Kind::Missing { v } => ("missing", Some(c(&p.v.calls[*v])), None),
            Kind::Extra { o } => ("extra", None, Some(c(&p.o.calls[*o]))),
            Kind::Unequal { v, o, .. } => ("unequal", Some(c(&p.v.calls[*v])), Some(c(&p.o.calls[*o]))),
        };
        let fields = if let Kind::Unequal { fields, .. } = &k { fields.clone() } else { Vec::new() };
        Some(json!({"tt": tt(p), "vanilla_f": p.v.f, "ours_f": p.o.f, "kind": kind, "vanilla": v, "ours": o, "fields": fields}))
    });
    let sorted = |s: HashSet<String>| {
        let mut v: Vec<String> = s.into_iter().collect();
        v.sort();
        v
    };
    json!({"frames": r.frames.len(), "moved": r.moved.len(), "reorders": r.reorders.len(), "structural": sorted(skip.fns), "unreached": sorted(skip.unreached),"per_frame": sorted(skip.cadence), "first": first})
}
