//! `porttags lint [--fix]`: every non-const `/// port:` fn of rsf-server carries `#[hit]` (or
//! `#[port]`, which sets the same bit), else its coverage never records and the selective gate
//! can't see changes to it. `--fix` adds the attribute above the signature.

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

pub fn lint(fix: bool) -> Result<u8, String> {
    let mut files = Vec::new();
    rs_files(Path::new(SRC), &mut files)?;
    files.sort();
    let (mut missing, mut fns_total) = (0, 0);
    for f in &files {
        let src = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let ff = fns::parse(&src).map_err(|e| format!("{}:{e}", f.display()))?;
        fns_total += ff.fns.iter().filter(|p| p.tag.is_some()).count();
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
    Ok(u8::from(missing > 0 && !fix))
}
