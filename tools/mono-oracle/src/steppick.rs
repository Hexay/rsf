//! stepdiff's input (docs/oracle/STEPDIFF.md § Input): one vector of `F` from
//! `<file>[#<seq|src>]` (a raw probe.jsonl with vector probes, or a data/vectors jsonl) or a
//! calldiff `calldiff.first.json` (its `input`).

use std::path::Path;

use rsf_vectors::Vector;
use rsf_vectors::extract::{Options, extract};
use serde_json::Value;

pub fn pick(f: &str, spec: &str, scratch: &Path) -> Result<Vector, String> {
    let spec = if spec.ends_with(".json") { calldiff_input(spec)? } else { spec.to_owned() };
    // the first `#` after the file name: a src holds its own (`tree-addition#347`)
    let name_at = spec.rfind('/').map_or(0, |i| i + 1);
    let (path, tag) = match spec[name_at..].find('#') {
        Some(i) => (spec[..name_at + i].to_owned(), Some(spec[name_at + i + 1..].to_owned())),
        None => (spec.clone(), None),
    };
    let path = Path::new(&path);
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let first: Value = text.lines().find(|l| !l.trim().is_empty()).and_then(|l| serde_json::from_str(l).ok()).unwrap_or_default();
    let all = if first.get("src").is_some() {
        rsf_vectors::format::load(path)?
    } else {
        let _ = std::fs::remove_dir_all(scratch);
        extract(path, scratch, &Options { cap: usize::MAX, per_shape: usize::MAX, map: None, around: false })?;
        let p = scratch.join(format!("{f}.jsonl"));
        if !p.exists() {
            return Err(format!("{}: no {f} record with pre/post (arm it as a vector probe: PROBES.md § Vectors)", path.display()));
        }
        rsf_vectors::format::load(&p)?
    };
    let hit = |v: &Vector| tag.as_deref().is_none_or(|t| v.src == t || v.src.ends_with(&format!("#{t}")));
    all.into_iter()
        .find(|v| v.f == f && hit(v))
        .ok_or_else(|| format!("{}: no {f} vector{}", path.display(), tag.map(|t| format!(" #{t}")).unwrap_or_default()))
}

fn calldiff_input(path: &str) -> Result<String, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| format!("{path}: {e}"))?;
    v["input"].as_str().map(str::to_owned).ok_or_else(|| {
        format!("{path}: calldiff's call has no vanilla pre (`input` null); re-arm {} as a vector probe and re-run the window", v["fn"])
    })
}

/// The picked vector as the one line of `dir/<F>.jsonl`, ours' `RSF_VECTORS_DIR`.
pub fn write(v: &Vector, dir: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let line = serde_json::to_string(v).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{}.jsonl", v.f)), format!("{line}\n")).map_err(|e| e.to_string())
}
