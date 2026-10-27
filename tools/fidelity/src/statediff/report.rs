//! `report.json` (the whole [`Report`]) and `report.md` (open findings first, by kind; value
//! mismatches by relative error; long one-side lists cut per section).

use super::{Finding, Kind, Report};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// One-side names listed per section in the markdown (all of them are in report.json).
const LIST_CAP: usize = 60;

pub fn write(dir: &Path, r: &Report) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let json = serde_json::to_string_pretty(r).map_err(|e| e.to_string())?;
    let put = |name: &str, text: String| {
        let p = dir.join(name);
        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
    };
    put("report.json", json)?;
    put("report.md", markdown(r))
}

fn short(v: &Option<Value>) -> String {
    let s = v.as_ref().map_or_else(|| "-".into(), |v| v.to_string());
    if s.len() > 120 { format!("{}...", &s[..s.floor_char_boundary(117)]) } else { s }
}

fn section(key: &str) -> &str {
    key.split('.').next().unwrap_or(key)
}

pub fn counts(r: &Report) -> BTreeMap<Kind, (usize, usize)> {
    let mut m: BTreeMap<Kind, (usize, usize)> = BTreeMap::new();
    for f in &r.findings {
        let e = m.entry(f.kind).or_default();
        if f.allowed.is_some() { e.1 += 1 } else { e.0 += 1 }
    }
    m
}

pub fn markdown(r: &Report) -> String {
    let mut s = String::new();
    let side = |x: &super::Side| format!("`{}` ({} {} {})", x.path, x.source, x.build, x.scene);
    let _ = writeln!(s, "# statediff\n\n- a: {}\n- b: {}", side(&r.a), side(&r.b));
    let _ = writeln!(s, "- tolerance: rel {} abs {}", r.tol.rel, r.tol.abs);
    let matched: Vec<String> = r.matched.iter().map(|(k, n)| format!("{k} {n}")).collect();
    let _ = writeln!(s, "- matched in both: {}", matched.join(", "));
    for (k, (open, allowed)) in counts(r) {
        let _ = writeln!(s, "- {}: {open} open, {allowed} allow-listed", k.label());
    }
    let open: Vec<&Finding> = r.open().collect();
    values(&mut s, "Value mismatches (by relative error)", open.iter().filter(|f| f.kind == Kind::Value));
    plain(&mut s, "Type mismatches", open.iter().filter(|f| f.kind == Kind::Type));
    plain(&mut s, "Keyword differences (a-only / b-only)", open.iter().filter(|f| f.kind == Kind::Keywords));
    for (kind, title) in [(Kind::OnlyA, "Only in a"), (Kind::OnlyB, "Only in b")] {
        one_side(&mut s, title, open.iter().copied().filter(|f| f.kind == kind));
    }
    let allowed: Vec<&Finding> = r.findings.iter().filter(|f| f.allowed.is_some()).collect();
    if !allowed.is_empty() {
        let _ = writeln!(s, "\n## Allow-listed\n");
        for f in allowed {
            let _ = writeln!(s, "- `{}` ({}): {}", f.key, f.kind.label(), f.allowed.as_deref().unwrap_or(""));
        }
    }
    s
}

fn values<'a>(s: &mut String, title: &str, it: impl Iterator<Item = &'a &'a Finding>) {
    let v: Vec<_> = it.collect();
    if v.is_empty() {
        return;
    }
    let _ = writeln!(s, "\n## {title}\n\n| key | a | b | rel | flags | set by |\n|---|---|---|---|---|---|");
    for f in v {
        let by = match (&f.by_a, &f.by_b) {
            (None, None) => String::new(),
            (a, b) => format!("{} / {}", a.as_deref().unwrap_or("-"), b.as_deref().unwrap_or("-")),
        };
        let _ = writeln!(
            s,
            "| `{}` | {} | {} | {:.3e} | {} | {by} |",
            f.key,
            short(&f.a),
            short(&f.b),
            f.rel,
            f.flags.join("; ")
        );
    }
}

fn plain<'a>(s: &mut String, title: &str, it: impl Iterator<Item = &'a &'a Finding>) {
    let v: Vec<_> = it.collect();
    if v.is_empty() {
        return;
    }
    let _ = writeln!(s, "\n## {title}\n");
    for f in v {
        let _ = writeln!(s, "- `{}`: {} / {} {}", f.key, short(&f.a), short(&f.b), f.flags.join("; "));
    }
}

fn one_side<'a>(s: &mut String, title: &str, it: impl Iterator<Item = &'a Finding>) {
    let mut by_section: BTreeMap<&str, Vec<&Finding>> = BTreeMap::new();
    for f in it {
        by_section.entry(section(&f.key)).or_default().push(f);
    }
    if by_section.is_empty() {
        return;
    }
    let _ = writeln!(s, "\n## {title}\n");
    for (sec, v) in by_section {
        let _ = writeln!(s, "- **{sec}** ({}):", v.len());
        for f in v.iter().take(LIST_CAP) {
            let _ = writeln!(s, "  - `{}`", f.key);
        }
        if v.len() > LIST_CAP {
            let _ = writeln!(s, "  - ... {} more in report.json", v.len() - LIST_CAP);
        }
    }
}
