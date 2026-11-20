//! `porttags lint [--fix]`: every non-const `/// port:` fn of rsf-server carries `#[hit]` (or
//! `#[port]`, which sets the same bit), and of each `TRACKED` crate `#[rsf_port::track]`; else its
//! coverage never records and the selective gate can't see changes to it. `--fix` adds the
//! attribute above the signature.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::fns::{self, FnItem};

pub const SRC: &str = "crates/rsf-server/src";
/// Library crates whose port fns record coverage through `rsf_cover` (they depend on rsf-port and rsf-cover).
pub const TRACKED: &[&str] = &["crates/rsf-farm/src"];

#[derive(Clone, Copy)]
struct Rule {
    dir: &'static str,
    attr: &'static str,
    has: fn(&FnItem) -> bool,
}

const RULES: &[Rule] = &[Rule { dir: SRC, attr: "#[crate::probe::hit]", has: |f| f.instrumented }];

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

/// Then new rsf-server port fns vanilla calls need vectors (`vectors::check_new`).
pub fn lint(fix: bool, base: &str) -> Result<u8, String> {
    let tracked = TRACKED.iter().map(|dir| Rule { dir, attr: "#[rsf_port::track]", has: |f| f.tracked });
    let (mut bad, mut tags) = (0, BTreeMap::new());
    for r in RULES.iter().copied().chain(tracked) {
        bad += lint_dir(&r, fix, &mut tags)?;
    }
    if fix {
        return Ok(0);
    }
    let server: BTreeMap<String, BTreeSet<String>> = tags.into_iter().filter(|(f, _)| f.starts_with(SRC)).collect();
    let unvectored = crate::vectors::check_new(base, &server)?.unwrap_or(0);
    if unvectored > 0 {
        println!("porttags lint: {unvectored} new port fns vanilla calls lack vectors");
    }
    Ok(u8::from(bad > 0 || unvectored > 0))
}

/// The port fns of `r.dir` lacking `r.attr`, listed or (`fix`) given it; each file's tags into `tags`.
fn lint_dir(r: &Rule, fix: bool, tags: &mut BTreeMap<String, BTreeSet<String>>) -> Result<usize, String> {
    let mut files = Vec::new();
    rs_files(Path::new(r.dir), &mut files)?;
    files.sort();
    let (mut missing, mut fns_total) = (0, 0);
    for f in &files {
        let src = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let ff = fns::parse(&src).map_err(|e| format!("{}:{e}", f.display()))?;
        fns_total += ff.fns.iter().filter(|p| p.tag.is_some()).count();
        tags.insert(f.display().to_string(), ff.fns.iter().filter_map(|p| p.tag.clone()).collect());
        let bare: Vec<&FnItem> = ff.fns.iter().filter(|p| p.tag.is_some() && !(r.has)(p) && !p.exempt).collect();
        missing += bare.len();
        if bare.is_empty() {
            continue;
        }
        if !fix {
            for p in &bare {
                println!("{}:{} {} lacks {}", f.display(), p.sig_line, p.tag.as_deref().unwrap_or_default(), r.attr);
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
                out.push_str(r.attr);
                out.push('\n');
            }
            out.push_str(l);
        }
        std::fs::write(f, out).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    let verb = if fix { "added" } else { "missing" };
    println!("porttags lint: {}: {fns_total} port fns in {} files, {missing} {verb} {}", r.dir, files.len(), r.attr);
    Ok(missing)
}
