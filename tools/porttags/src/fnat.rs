//! `porttags fn-at [--rev REV]`: each stdin `<file>:<line>` as `<file>:<line> <file>::<fn>` (the innermost fn
//! holding the line; `<file>` alone when none, or the file is unreadable or not Rust). REV unset = the worktree.
//! tools/ab-bytes.sh compares det-spawns `site`s by it: a line shift is no DIFF, a move to another fn is.

use std::collections::BTreeMap;
use std::io::BufRead;

use crate::{diff, fns};

pub fn fn_at(rev: Option<&str>) -> Result<u8, String> {
    let mut files: BTreeMap<String, Option<fns::FileFns>> = BTreeMap::new();
    for l in std::io::stdin().lock().lines() {
        let l = l.map_err(|e| format!("stdin: {e}"))?;
        let Some((path, n)) = l.trim().rsplit_once(':') else { continue };
        let Ok(n) = n.parse::<usize>() else { continue };
        let ff = files.entry(path.to_owned()).or_insert_with(|| {
            diff::content(rev, path).filter(|_| path.ends_with(".rs")).and_then(|s| fns::parse(&s).ok())
        });
        match ff.as_ref().and_then(|f| f.enclosing(n, |_| true)) {
            Some(f) => println!("{path}:{n} {path}::{}", f.ident),
            None => println!("{path}:{n} {path}"),
        }
    }
    Ok(0)
}
