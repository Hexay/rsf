//! `porttags lint [--fix]`: every non-const `/// port:` fn of rsf-server carries `#[hit]` (or
//! `#[port]`, which sets the same bit), else its coverage never records and the selective gate
//! can't see changes to it. `--fix` adds the attribute above the signature. Then new port fns
//! vanilla calls need vectors (`vectors::check_new`), port lines name one method (`tagline.rs`),
//! rsf-server's lib holds no `cfg(test)`, and no new tag line fails to resolve (`ledger.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::fns;

pub const SRC: &str = "crates/rsf-server/src";
const ATTR: &str = "#[crate::probe::hit]";

pub fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for e in rd.filter_map(Result::ok) {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out)?;
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
    Ok(())
}

pub fn lint(fix: bool, base: &str) -> Result<u8, String> {
    let mut files = Vec::new();
    rs_files(Path::new(SRC), &mut files)?;
    files.sort();
    let (mut missing, mut fns_total) = (0, 0);
    let mut tags = BTreeMap::new();
    for f in &files {
        let src = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let ff = fns::parse(&src).map_err(|e| format!("{}:{e}", f.display()))?;
        fns_total += ff.fns.iter().filter(|p| p.tag.is_some()).count();
        tags.insert(f.display().to_string(), ff.fns.iter().filter_map(|p| p.tag.clone()).collect::<BTreeSet<_>>());
        let bare: Vec<&fns::FnItem> = ff.fns.iter().filter(|p| p.tag.is_some() && !p.instrumented && !p.exempt).collect();
        missing += bare.len();
        if bare.is_empty() {
            continue;
        }
        if !fix {
            for p in &bare {
                println!("{}:{} {} lacks {ATTR}", f.display(), p.sig_line, p.tag.as_deref().unwrap_or_default());
            }
            continue;
        }
        let mut at: Vec<usize> = bare.iter().map(|p| p.sig_line).collect();
        at.sort_unstable();
        at.dedup();
        let mut out = String::with_capacity(src.len() + at.len() * 32);
        for (i, l) in src.split_inclusive('\n').enumerate() {
            if at.binary_search(&(i + 1)).is_ok() {
                out.push_str(&l[..l.len() - l.trim_start().len()]);
                out.push_str(ATTR);
                out.push('\n');
            }
            out.push_str(l);
        }
        std::fs::write(f, out).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    let verb = if fix { "added" } else { "missing" };
    println!("porttags lint: {fns_total} port fns in {} files, {missing} {verb} {ATTR}", files.len());
    if fix {
        return Ok(0);
    }
    let multi = crate::tagline::check()?;
    if multi > 0 {
        println!("porttags lint: {multi} port lines name several methods");
    }
    let cfg_test = cfg_test(&files)?;
    let unvectored = crate::vectors::check_new(base, &tags)?.unwrap_or(0);
    if unvectored > 0 {
        println!("porttags lint: {unvectored} new port fns vanilla calls lack vectors");
    }
    // the ledger scan aborts on a multi-method line, which `multi` already reports
    let unresolved = if multi > 0 { 0 } else { crate::ledger::check(base)?.unwrap_or(0) };
    Ok(u8::from(missing > 0 || unvectored > 0 || multi > 0 || cfg_test > 0 || unresolved > 0))
}

/// `cfg(test)` / `cfg_attr(test, …)` attributes in rsf-server's lib: each one brings back a whole-lib
/// test compile (the lib has `test = false`).
fn cfg_test(files: &[PathBuf]) -> Result<usize, String> {
    let mut n = 0;
    for f in files {
        let src = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        for (i, l) in src.lines().enumerate() {
            let t = l.trim_start();
            let attr = t.starts_with("#[cfg") || t.starts_with("#![cfg");
            if attr && t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| w == "test") {
                println!("{}:{} cfg(test) in rsf-server's lib: move the test to crates/rsf-server/tests/server/ (docs/server/SERVER.md § Tests)", f.display(), i + 1);
                n += 1;
            }
        }
    }
    Ok(n)
}
