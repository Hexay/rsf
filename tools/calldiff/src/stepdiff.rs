//! The hand-off to fix-stepdiff's `task stepdiff` (a statement-level vanilla-vs-ours replay of one
//! call): it replays a vanilla record that carries `pre` (a vector probe's, PROBES.md § Vectors),
//! named `<probe.jsonl>#<seq>`. Without `pre` the report names the vector probe file to re-arm.

use std::path::Path;

use serde_json::{Value, json};

use super::align::{Kind, Paired};
use super::load::{Call, path};

/// Vanilla's side of the divergence: none for a call only ours makes.
fn vanilla<'a>(p: &'a Paired, k: &Kind) -> Option<&'a Call> {
    match k {
        Kind::Missing { v } | Kind::Unequal { v, .. } => Some(&p.v.calls[*v]),
        Kind::Extra { .. } => None,
    }
}

fn abs(p: &Path) -> String {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).display().to_string()
}

/// `--input` for stepdiff: `<abs probe.jsonl>#<seq>` when the record has `pre`.
pub fn input(probe: &Path, p: &Paired, k: &Kind) -> Option<String> {
    vanilla(p, k).filter(|c| c.vector).map(|c| format!("{}#{}", abs(probe), c.seq))
}

/// The generated vector probe files arming `f` (data/vector-probes/server/<system>.toml).
fn probe_files(f: &str) -> Vec<String> {
    let Some(root) = super::site::root() else { return Vec::new() };
    let dir = root.join("data/vector-probes/server");
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let want = format!("fn = \"{f}\"");
    let mut out: Vec<String> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml") && std::fs::read_to_string(p).is_ok_and(|s| s.lines().any(|l| l.trim() == want)))
        .map(|p| p.strip_prefix(&root).unwrap_or(&p).display().to_string())
        .collect();
    out.sort();
    out
}

/// The report's stepdiff lines.
pub fn lines(probe: &Path, p: &Paired, k: &Kind) -> Vec<String> {
    let f = p.fn_of(k);
    if let Some(i) = input(probe, p, k) {
        return vec![format!("  stepdiff: task stepdiff -- {f} --input {i}")];
    }
    if vanilla(p, k).is_none() {
        return vec!["  stepdiff: none (a call only ours makes: no vanilla record to replay)".into()];
    }
    let files = probe_files(f);
    let arm = if files.is_empty() {
        format!("no vector probe arms {f}: `replay probes-gen --vectors <system>` with it in include.txt")
    } else {
        format!("re-run the window with `--probes {}`", files.join("` or `--probes "))
    };
    vec![format!("  stepdiff: vanilla's record has no `pre` ({f} not armed as a vector probe); {arm}")]
}

/// The divergent call as calldiff's record file (`calldiff.first.json`); `input` is stepdiff's.
pub fn record(probe: &Path, trace: &Path, build: Option<&str>, p: &Paired, k: &Kind) -> Value {
    let args = |c: &Call| c.v.iter().filter(|(n, _)| *n != "ret").map(|(n, x)| (n.clone(), x.clone())).collect::<serde_json::Map<_, _>>();
    let o = match k {
        Kind::Unequal { o, .. } | Kind::Extra { o } => Some(&p.o.calls[*o]),
        Kind::Missing { .. } => None,
    };
    let v = vanilla(p, k);
    let kind = match k {
        Kind::Missing { .. } => "missing",
        Kind::Extra { .. } => "extra",
        Kind::Unequal { .. } => "unequal",
    };
    json!({
        "fn": p.fn_of(k),
        "kind": kind,
        "tt": p.t(),
        "vanilla_f": p.v.f,
        "seq": v.map(|c| c.seq),
        "this": v.and_then(|c| c.ent),
        "user": v.and_then(|c| c.user),
        "args": v.map(args),
        "ret": {"vanilla": v.and_then(|c| c.v.get("ret")), "ours": o.and_then(|c| c.v.get("ret"))},
        "ours": o.map(|c| json!({"this": c.ent, "args": args(c)})),
        "path": v.or(o).map(|c| {
            let calls = if v.is_some() { &p.v.calls } else { &p.o.calls };
            let i = calls.iter().position(|x| std::ptr::eq(x, c)).unwrap_or(0);
            path(calls, i).iter().map(|x| x.f.clone()).collect::<Vec<_>>()
        }),
        "probe": abs(probe),
        "trace": abs(trace),
        "build": build,
        "input": input(probe, p, k),
    })
}
