//! stepdiff's vanilla half: a vector replayed through a `rsre steptrace` overlay
//! (`RSF_MONO_MANAGED`), its logged steps resolved to their C# lines (docs/oracle/STEPDIFF.md).

use std::path::Path;

use rsf_vectors::Vector;
use serde_json::Value;

use crate::mono::Mono;
use crate::steplog::{self, Step, Val};
use crate::vport::MonoPort;

/// One `sites.json` row: where a logged value was stored.
#[derive(Debug, Clone)]
pub struct SiteInfo {
    pub method: String,
    /// The decompiled method's file (under out/stepdiff).
    pub src: String,
    pub il: i64,
    pub kind: String,
    pub target: String,
    pub ty: String,
    pub line: i64,
    pub text: String,
}

pub fn load_sites(path: &Path) -> Result<Vec<SiteInfo>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("{}: {e} (run `rsre steptrace` first)", path.display()))?;
    let rows: Vec<Value> = serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    let s = |r: &Value, k: &str| r[k].as_str().unwrap_or_default().to_owned();
    let i = |r: &Value, k: &str| r[k].as_i64().unwrap_or_default();
    Ok(rows
        .iter()
        .map(|r| SiteInfo { method: s(r, "method"), src: s(r, "src"), il: i(r, "il"), kind: s(r, "kind"), target: s(r, "target"), ty: s(r, "type"), line: i(r, "line"), text: s(r, "text") })
        .collect())
}

/// Site `id`: a `sites.json` row, or a reserved draw site ([`steplog::DRAW`]).
pub fn site(sites: &[SiteInfo], id: u32) -> Option<&SiteInfo> {
    static DRAWS: std::sync::LazyLock<Vec<SiteInfo>> = std::sync::LazyLock::new(|| {
        steplog::DRAWS
            .iter()
            .map(|(name, ty)| SiteInfo { method: "UnityEngine.Random".into(), src: String::new(), il: 0, kind: "draw".into(), target: (*name).into(), ty: (*ty).into(), line: 0, text: format!("Random.{name}") })
            .collect()
    });
    match id.checked_sub(steplog::DRAW) {
        Some(k) => DRAWS.get(k as usize),
        None => sites.get(id as usize),
    }
}

/// The steps vanilla logs replaying `v` (its own `pre` → the traced method), its draws included,
/// and its error: a throw keeps the steps logged before it.
pub fn steps(m: &Mono, v: &Vector) -> (Vec<Step>, Result<(), String>) {
    let oracle = MonoPort { m, only: vec![v.f.clone()] };
    let (r, steps) = steplog::traced(|| oracle.observe(v));
    (steps, r.map(drop))
}

/// A value for the report: floats as value and bits, structs as their f32/i32 words.
pub fn show(ty: &str, v: &Val) -> String {
    match v {
        Val::Ref(name) => name.clone(),
        Val::Bits(b) if ty == "System.Single" && b.len() == 4 => float(b),
        Val::Bits(b) if ty == "System.Double" && b.len() == 8 => {
            let x = f64::from_bits(u64::from_le_bytes(b[..8].try_into().unwrap_or_default()));
            format!("{x:?} (0x{:016x})", x.to_bits())
        }
        Val::Bits(b) if b.len() <= 8 && !ty.starts_with("UnityEngine.") => {
            let signed = matches!(ty, "System.SByte" | "System.Int16" | "System.Int32" | "System.Int64");
            let fill = if signed && b.last().is_some_and(|x| x & 0x80 != 0) { 0xff } else { 0 };
            let mut w = [fill; 8];
            w[..b.len()].copy_from_slice(b);
            i64::from_le_bytes(w).to_string()
        }
        Val::Bits(b) if b.len() % 4 == 0 => format!("({})", b.chunks(4).map(float).collect::<Vec<_>>().join(", ")),
        Val::Bits(b) => format!("{b:02x?}"),
    }
}

fn float(b: &[u8]) -> String {
    let x = f32::from_bits(u32::from_le_bytes(b[..4].try_into().unwrap_or_default()));
    format!("{x:?} (0x{:08x})", x.to_bits())
}

/// Every `<f>.jsonl` under `root`, any depth, sorted.
pub fn vector_files(root: &Path, f: &str) -> Vec<std::path::PathBuf> {
    let want = format!("{f}.jsonl");
    let mut out = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().filter_map(Result::ok) {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.file_name().is_some_and(|n| n.to_string_lossy() == want) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// `steprun FN [N]`: the first N vectors of FN through the overlay, each step with its C# line.
pub fn run(m: &Mono, vectors: &Path, f: &str, sites: &Path, n: usize) -> Result<bool, String> {
    let table = load_sites(sites)?;
    let mut all = Vec::new();
    for p in vector_files(vectors, f) {
        all.extend(rsf_vectors::format::load(&p)?.into_iter().filter(|v| v.f == f));
    }
    all.truncate(n);
    if all.is_empty() {
        return Err(format!("no vectors for {f} in {}", vectors.display()));
    }
    for v in &all {
        println!("== {} [{}]", v.f, v.src);
        let (logged, r) = steps(m, v);
        for s in logged {
            let Some(si) = site(&table, s.site) else { return Err(format!("site {} not in {}", s.site, sites.display())) };
            println!("  L{:<4} IL_{:04x} {:<6} {:<32} = {:<40} | {}", si.line, si.il, si.kind, si.target, show(&si.ty, &s.val), si.text);
        }
        if let Err(e) = r {
            println!("  threw: {e}");
        }
    }
    Ok(true)
}
