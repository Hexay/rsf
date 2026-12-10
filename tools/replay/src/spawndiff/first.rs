//! The spawn stream's earliest divergence of each kind (take, parent, position, reparent, kill),
//! each with its frame and a few records of context, for `replay firstdiv`.

use std::collections::BTreeMap;
use std::path::Path;

use capdiff::names::Names;

use super::align::{Op, align_split, moved};
use super::lineage;
use super::report::Namer;
use super::stream::{self, Stream};

const CONTEXT: usize = 5;

pub struct First {
    pub stream: &'static str,
    pub frame: i64,
    pub what: String,
    pub context: Vec<String>,
}

/// `vanilla`/`ours`: det-spawns.jsonl paths; ours' frames shift by `offset`.
pub fn firsts(vanilla: &Path, ours: &Path, offset: i64, tol: f32, pool: &Names) -> Result<Vec<First>, String> {
    let a = stream::load(vanilla, 0, i64::MAX)?;
    let b = stream::load(ours, offset, i64::MAX)?;
    Ok(firsts_on(&a, &b, tol, pool))
}

/// [`firsts`] on loaded streams (whole, or scoped by `super::scope`).
pub fn firsts_on(a: &Stream, b: &Stream, tol: f32, pool: &Names) -> Vec<First> {
    let n = Namer::new(&a.names, pool);
    let ops = align_split(&a.takes, &b.takes);
    let mv = moved(&ops, &a.takes, &b.takes);
    let mut out = Vec::new();
    if let Some(o) = ops.iter().find(|o| !matches!(o, Op::Pair(..))) {
        let (frame, what) = match *o {
            Op::Missing(i) => (a.takes[i].frame, format!("missing in ours (or out of order): vanilla {}", n.take(&a.takes[i]))),
            Op::Extra(j) => (b.takes[j].frame, format!("extra in ours (or out of order): {}", n.take(&b.takes[j]))),
            Op::Pair(..) => unreachable!(),
        };
        out.push(First { stream: "takes", frame, what, context: context(a, b, &n, frame) });
    }
    let found = lineage::compare(&ops, &mv, a, b, &n, tol);
    for (key, name) in [("parent", "parent"), ("pos", "position"), ("reparent", "reparent")] {
        let s = &found.json[key];
        if let (Some(frame), Some(what)) = (s["frame"].as_i64(), s["first"].as_str()) {
            let what = format!("{what} ({} in all)", s["count"]);
            out.push(First { stream: name, frame, what, context: context(a, b, &n, frame) });
        }
    }
    if let Some((frame, what)) = first_kill(a, b, &n) {
        out.push(First { stream: "kills", frame, what, context: context(a, b, &n, frame) });
    }
    out
}

/// Boot progress while boot diverges (the exact prefix stays 0 then): the boot takes paired before
/// the first unpaired one, and that take's id (vanilla's, or ours' when ours took extra).
pub fn boot(vanilla: &Path, ours: &Path, offset: i64) -> Result<(usize, Option<u64>), String> {
    let a = stream::load(vanilla, 0, i64::MAX)?;
    let b = stream::load(ours, offset, i64::MAX)?;
    let ops = align_split(&a.takes, &b.takes);
    let boot = a.takes.partition_point(|t| t.frame < 0);
    let mut matched = 0;
    for o in &ops {
        match *o {
            Op::Pair(i, _) if i < boot => matched += 1,
            Op::Missing(i) if i < boot => return Ok((matched, Some(a.takes[i].id))),
            Op::Extra(j) if b.takes[j].frame < 0 => return Ok((matched, Some(b.takes[j].id))),
            _ => break,
        }
    }
    Ok((matched, None))
}

/// The first (frame, prefab) whose kill counts differ.
fn first_kill(a: &Stream, b: &Stream, n: &Namer) -> Option<(i64, String)> {
    let count = |s: &Stream| {
        let mut m: BTreeMap<(i64, u32), usize> = BTreeMap::new();
        s.kills.iter().for_each(|k| *m.entry((k.frame, k.prefab)).or_default() += 1);
        m
    };
    let (ka, kb) = (count(a), count(b));
    let mut keys: Vec<_> = ka.keys().chain(kb.keys()).copied().collect();
    keys.sort_unstable();
    let k = keys.into_iter().find(|k| ka.get(k) != kb.get(k))?;
    let (va, vb) = (ka.get(&k).unwrap_or(&0), kb.get(&k).unwrap_or(&0));
    Some((k.0, format!("{} killed vanilla {va} / ours {vb}", n.prefab(k.1))))
}

/// The last few takes of each side up to `frame`.
fn context(a: &Stream, b: &Stream, n: &Namer, frame: i64) -> Vec<String> {
    let side = |s: &Stream, who: &str| -> Vec<String> {
        let upto: Vec<_> = s.takes.iter().filter(|t| t.frame <= frame && t.frame >= frame - 1).collect();
        upto.iter().rev().take(CONTEXT).rev().map(|t| format!("{who} {}", n.take(t))).collect()
    };
    let mut v = side(a, "vanilla");
    v.extend(side(b, "ours   "));
    v
}
