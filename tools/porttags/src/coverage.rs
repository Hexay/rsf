//! Which regress coverage `porttags progress` counts as verified (docs/net/replay/REGRESS.md
//! § Port progress). `--coverage` names it: a coverage.json, a dir (every `coverage.json` under it),
//! or a run name (`last-<worktree>-<pid>`: that run's file in every out/regress entry). Default:
//! the newest nightly on the rev (tools/nightly.sh writes `out/nightly/<stamp>/head` and the
//! union `coverage.json`). Without one it falls back to every `out/regress/*/coverage.json`,
//! which concurrent runs rewrite, and warns.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::{diff, verified};

const NIGHTLIES: &str = "out/nightly";
const REGRESS: &str = "out/regress";
const FILE: &str = "coverage.json";

pub struct Coverage {
    pub hits: BTreeSet<String>,
    /// What was read, for the report.
    pub from: String,
}

pub fn load(arg: Option<&str>, rev: &str) -> Result<Coverage, String> {
    if let Some(a) = arg {
        let files = named(a);
        if files.is_empty() {
            return Err(format!("--coverage {a}: no {FILE} there (a file, a dir, or a run name under {REGRESS}/*/)"));
        }
        return read(&files, format!("--coverage {a}"));
    }
    let sha = diff::git(&["rev-parse", &format!("{rev}^{{commit}}")])?.trim().to_owned();
    if let Some(n) = newest_nightly(Path::new(NIGHTLIES), &sha) {
        return read(&[n.join(FILE)], format!("nightly {} on {rev} ({})", n.display(), &sha[..sha.len().min(10)]));
    }
    eprintln!(
        "porttags progress: WARNING no {NIGHTLIES}/*/head names {rev} ({}); counting every {REGRESS}/*/{FILE}, which concurrent runs rewrite (pass --coverage)",
        &sha[..sha.len().min(10)]
    );
    let files: Vec<PathBuf> = std::fs::read_dir(REGRESS)
        .map(|rd| rd.filter_map(Result::ok).map(|e| e.path().join(FILE)).filter(|p| p.is_file()).collect())
        .unwrap_or_default();
    read(&files, format!("every {REGRESS}/*/{FILE} (unstable)"))
}

fn named(a: &str) -> Vec<PathBuf> {
    let p = Path::new(a);
    if p.is_file() {
        return vec![p.to_owned()];
    }
    let mut out = Vec::new();
    if p.is_dir() {
        files_under(p, &mut out);
    } else if !a.contains('/')
        && let Ok(rd) = std::fs::read_dir(REGRESS)
    {
        out.extend(rd.filter_map(Result::ok).map(|e| e.path().join(a).join(FILE)).filter(|p| p.is_file()));
    }
    out.sort();
    out
}

pub fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for p in rd.filter_map(Result::ok).map(|e| e.path()) {
        if p.is_dir() {
            files_under(&p, out);
        } else if p.file_name().is_some_and(|n| n == FILE) {
            out.push(p);
        }
    }
}

/// The newest `<root>/<stamp>/` whose `head` is `sha` and that has a coverage.json.
pub fn newest_nightly(root: &Path, sha: &str) -> Option<PathBuf> {
    let mut stamps: Vec<PathBuf> = std::fs::read_dir(root).ok()?.filter_map(Result::ok).map(|e| e.path()).collect();
    stamps.sort();
    stamps.into_iter().rev().find(|d| {
        std::fs::read_to_string(d.join("head")).is_ok_and(|h| h.trim() == sha) && d.join(FILE).is_file()
    })
}

fn read(files: &[PathBuf], what: String) -> Result<Coverage, String> {
    let mut hits = BTreeSet::new();
    for p in files {
        let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        hits.extend(verified::parse_hits(&text).map_err(|e| format!("{}: {e}", p.display()))?);
    }
    Ok(Coverage { from: format!("{what}: {} file(s), {} hits", files.len(), hits.len()), hits })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_nightly_on_the_sha() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("porttags-nightlies-{}", std::process::id()));
        let nightly = |stamp: &str, head: Option<&str>, cov: bool| -> std::io::Result<()> {
            let d = root.join(stamp);
            std::fs::create_dir_all(&d)?;
            if let Some(h) = head {
                std::fs::write(d.join("head"), format!("{h}\n"))?;
            }
            if cov {
                std::fs::write(d.join(FILE), r#"{"hits":[]}"#)?;
            }
            Ok(())
        };
        nightly("20261121-100000", Some("aaa"), true)?;
        nightly("20261121-110000", Some("aaa"), true)?;
        nightly("20261121-120000", Some("aaa"), false)?;
        nightly("20261121-130000", Some("bbb"), true)?;
        nightly("20261121-140000", None, true)?;
        let got = newest_nightly(&root, "aaa");
        let none = newest_nightly(&root, "ccc");
        std::fs::remove_dir_all(&root)?;
        assert_eq!(got, Some(root.join("20261121-110000")));
        assert_eq!(none, None);
        Ok(())
    }
}
