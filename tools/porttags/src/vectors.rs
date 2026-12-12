//! The port harness in the gate (research/port-harness-design.md § 6; docs/net/replay/REGRESS.md §
//! Selective gate). Decision 1: `select --vectors` skips regress when every changed fn passes its
//! vectors. Decision 2: `lint` fails a new rsf-server port fn vanilla calls (census) without
//! vectors, unless a commit since the base carries `Vector-Skip: <Type.Method>: <why>`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use crate::diff;

/// Passing vectors a fn needs (and no fail or skip): two of each outcome shape at the
/// commit cap's `PER_SHAPE 2`.
pub const MIN_PASS: usize = 2;
const VECTORS: &str = "data/vectors/server";
const CENSUS: &str = "out/census";
const TRAILER: &str = "Vector-Skip:";

/// Every tag passes in `status` (tests/vectors.rs `RSF_VECTORS_STATUS`).
pub fn all_pass(status: &str, tags: &BTreeSet<String>) -> Result<bool, String> {
    let text = std::fs::read_to_string(status).map_err(|e| format!("{status}: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{status}: {e}"))?;
    Ok(tags.iter().all(|t| v.get(t).is_some_and(passes)))
}

/// A status entry with [`MIN_PASS`] passes and no fail or skip.
pub fn passes(c: &Value) -> bool {
    let n = |k: &str| c.get(k).and_then(Value::as_u64).unwrap_or(0) as usize;
    n("pass") >= MIN_PASS && n("fail") == 0 && n("fail_unmodelled") == 0 && n("skip") == 0
}

/// Decision 2 over the working tree against merge-base(`base`, HEAD); `tags` = every rsf-server
/// file's port tags now. Prints each offender; returns their count (`None` = not checked).
pub fn check_new(base: &str, tags: &BTreeMap<String, BTreeSet<String>>) -> Result<Option<usize>, String> {
    let called = census()?;
    if called.is_empty() {
        println!("porttags lint: no {CENSUS}/<build>.json, new port fns' vectors not checked");
        return Ok(None);
    }
    let Ok(mb) = diff::git(&["merge-base", base, "HEAD"]) else {
        println!("porttags lint: no merge-base with {base}, new port fns' vectors not checked");
        return Ok(None);
    };
    let mb = mb.trim();
    let changes = diff::changes(mb, None)?;
    let touched: BTreeSet<&str> = changes.iter().filter_map(|c| c.new.as_deref()).collect();
    let mut old: BTreeSet<String> = tags.iter().filter(|(p, _)| !touched.contains(p.as_str())).flat_map(|(_, t)| t.clone()).collect();
    for p in changes.iter().filter_map(|c| c.old.as_deref()).filter(|p| tags_file(p)) {
        old.extend(file_tags(&diff::content(Some(mb), p).unwrap_or_default()));
    }
    let new: BTreeSet<&String> = touched.iter().filter_map(|p| tags.get(*p)).flatten().filter(|t| !old.contains(*t)).collect();
    let (have, skips) = (vector_fns(Path::new(VECTORS)), trailers(mb)?);
    let mut bad = 0;
    for t in new {
        let Some(calls) = called.get(t) else { continue };
        if have.contains(t) || skips.contains(t) {
            continue;
        }
        bad += 1;
        println!("{t}: new port fn, vanilla calls it ({calls} in the census), no {VECTORS}/**/{t}.jsonl: capture (PROBES.md § Vectors) or a commit trailer `{TRAILER} {t}: <why>`");
    }
    Ok(Some(bad))
}

fn tags_file(path: &str) -> bool {
    path.starts_with(crate::lint::SRC) && path.ends_with(".rs") && !crate::select::is_test(path)
}

pub fn file_tags(src: &str) -> BTreeSet<String> {
    crate::fns::parse(src).map(|f| f.fns.into_iter().filter_map(|p| p.tag).collect()).unwrap_or_default()
}

/// Census name → calls, over every `out/census/<build>.json`.
fn census() -> Result<BTreeMap<String, u64>, String> {
    Ok(census_methods()?.into_iter().map(|(n, m)| (n, m.calls)).collect())
}

#[derive(Debug, Default)]
pub struct Called {
    pub calls: u64,
    /// The census' systems (data/systems.toml); empty when none claims it.
    pub systems: BTreeSet<String>,
    /// The census keys (`Type::Method(params)`): one per overload vanilla called.
    pub keys: BTreeSet<String>,
}

/// Census name → calls and systems, over every `out/census/<build>.json`.
pub fn census_methods() -> Result<BTreeMap<String, Called>, String> {
    let mut out = BTreeMap::<String, Called>::new();
    let Ok(rd) = std::fs::read_dir(CENSUS) else { return Ok(out) };
    for p in rd.filter_map(Result::ok).map(|e| e.path()) {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.ends_with(".json") || name.ends_with(".raw.json") {
            continue;
        }
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?)
            .map_err(|e| format!("{}: {e}", p.display()))?;
        for m in v["Methods"].as_array().into_iter().flatten() {
            if let Some(n) = m["Name"].as_str() {
                let c = out.entry(n.to_owned()).or_default();
                c.calls += m["Total"].as_u64().unwrap_or(0);
                c.systems.extend(m["Systems"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned));
                c.keys.extend(m["Key"].as_str().map(str::to_owned));
            }
        }
    }
    Ok(out)
}

/// Fns with a `<Type.Method>.jsonl` anywhere under `dir`.
fn vector_fns(dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for p in rd.filter_map(Result::ok).map(|e| e.path()) {
        if p.is_dir() {
            out.extend(vector_fns(&p));
        } else if let Some(f) = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".jsonl")) {
            out.insert(f.to_owned());
        }
    }
    out
}

/// `Vector-Skip: <T.M>[(Params)]: <why>` trailers of the commits since `mb` (a reason is required);
/// the hint is dropped, as fn tags drop it.
fn trailers(mb: &str) -> Result<BTreeSet<String>, String> {
    Ok(parse_trailers(&diff::git(&["log", "--format=%B", &format!("{mb}..HEAD")])?))
}

pub fn parse_trailers(log: &str) -> BTreeSet<String> {
    log.lines()
        .filter_map(|l| l.trim().strip_prefix(TRAILER))
        .filter_map(|r| r.split_once(':'))
        .filter(|(_, why)| !why.trim().is_empty())
        .map(|(t, _)| crate::tagline::name(t.trim()).to_owned())
        .collect()
}
