//! Where a reported fn lives: ours' `/// port: T.M` lines (and `/// inlines:` hosts) under
//! `crates/`, and vanilla's method in rsre's decompile, `out/decomp/<build>/src/<asm>/[<ns>/]<T>.cs`.
//! Paths are relative to the repo root (the nearest ancestor of the cwd holding `crates/`).

use std::path::{Path, PathBuf};

pub fn root() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors().find(|d| d.join("crates").is_dir()).map(Path::to_path_buf)
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>, ext: &str) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_none_or(|n| n != "target" && n != "generated") {
                rs_files(&p, out, ext);
            }
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

/// The tag a `/// port:` line names first (porttags lint keeps it to one), without its `(hint)`.
fn port_tag(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix("///")?.trim_start().strip_prefix("port:")?.trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+'))).unwrap_or(rest.len());
    Some(rest[..end].trim_end_matches(['.', '+']))
}

fn inlines(line: &str) -> Option<impl Iterator<Item = &str>> {
    let rest = line.trim_start().strip_prefix("///")?.trim_start().strip_prefix("inlines:")?;
    Some(rest.split(',').map(|t| t.trim().trim_end_matches('.')))
}

/// Ours' sites of `f`: `file:line` of each `/// port: f` line, and of each `/// inlines:` naming it.
pub fn ours(f: &str) -> Vec<String> {
    let Some(root) = root() else { return Vec::new() };
    let mut files = Vec::new();
    rs_files(&root.join("crates"), &mut files, "rs");
    files.sort();
    let mut out = Vec::new();
    for p in files {
        let Ok(src) = std::fs::read_to_string(&p) else { continue };
        if !src.contains(f) {
            continue;
        }
        let rel = p.strip_prefix(&root).unwrap_or(&p).display().to_string();
        for (n, line) in src.lines().enumerate() {
            if port_tag(line) == Some(f) {
                out.push(format!("{rel}:{}", n + 1));
            } else if inlines(line).is_some_and(|mut t| t.any(|t| t == f)) {
                out.push(format!("{rel}:{} (inlined)", n + 1));
            }
        }
    }
    out
}

/// `out/decomp/<build>/src`: `build`, else the newest build decompiled.
fn decomp(root: &Path, build: Option<&str>) -> Option<PathBuf> {
    let base = root.join("out/decomp");
    let b = match build {
        Some(b) => b.to_owned(),
        None => std::fs::read_dir(&base).ok()?.flatten().filter_map(|e| e.file_name().to_str()?.parse::<u64>().ok()).max()?.to_string(),
    };
    Some(base.join(b).join("src")).filter(|p| p.is_dir())
}

/// A declaration of `m` (not a call: a modifier or return type before it, no `;` after).
fn declares(line: &str, m: &str) -> bool {
    let t = line.trim_start();
    let Some(at) = t.find(&format!(" {m}(")).or_else(|| t.find(&format!(" {m}<"))) else { return false };
    let head = &t[..at];
    !t.trim_end().ends_with(';') && !head.contains(['=', '.', '(', '"']) && !head.starts_with("return") && !head.is_empty()
}

/// Vanilla's `T.M` in the decompile: `path:line` (the type's own file first, then nested types'
/// outer files), else the type's file alone, else `None`.
pub fn vanilla(f: &str, build: Option<&str>) -> Option<String> {
    let root = root()?;
    let src = decomp(&root, build)?;
    let (ty, m) = f.rsplit_once('.')?;
    let m = m.split('(').next().unwrap_or(m);
    let mut files = Vec::new();
    rs_files(&src, &mut files, "cs");
    // `Outer.Inner.M`: Inner's file, else Outer's; Assembly-CSharp before others, ProtoBuf last
    let names: Vec<&str> = ty.rsplit('.').collect();
    let rank = |p: &Path| (p.components().any(|c| c.as_os_str() == "ProtoBuf"), !p.starts_with(src.join("Assembly-CSharp")));
    for name in names {
        let mut hits: Vec<&PathBuf> = files.iter().filter(|p| p.file_stem().is_some_and(|s| s == name)).collect();
        hits.sort_by_key(|p| rank(p));
        let rel = |p: &Path| p.strip_prefix(&root).unwrap_or(p).display().to_string();
        for p in &hits {
            let Ok(text) = std::fs::read_to_string(p) else { continue };
            if let Some(n) = text.lines().position(|l| declares(l, m)) {
                return Some(format!("{}:{}", rel(p), n + 1));
            }
        }
        if let Some(p) = hits.first() {
            return Some(format!("{} ({m} not found)", rel(p)));
        }
    }
    None
}
