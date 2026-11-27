//! Deleting a run dir or its log under the shared `out/`: the same refusals as tools/rm-out.sh (see its
//! header): never the shared out or anything above it, a direct child of it, or `out/regress/<entry>`.

use std::io;
use std::path::{Path, PathBuf};

/// Removes `p` (a dir recursively; a file or symlink itself) unless [`protected`] under the cwd's `out`
/// (none, as in a crate's unit tests: nothing to protect).
pub fn remove(p: &Path) -> io::Result<()> {
    match std::fs::canonicalize("out") {
        Ok(out) => remove_under(p, &out),
        Err(_) => remove_unguarded(p),
    }
}

fn remove_under(p: &Path, out: &Path) -> io::Result<()> {
    let r = resolved(p)?;
    if let Some(why) = protected(&r, out) {
        return Err(io::Error::other(format!("refused to delete {} ({}): {why}", p.display(), r.display())));
    }
    remove_unguarded(p)
}

fn remove_unguarded(p: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(p)?;
    if meta.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }
}

/// `p` with every component but the last resolved: a symlink is judged where it sits, not where it points.
fn resolved(p: &Path) -> io::Result<PathBuf> {
    let name = p.file_name().ok_or_else(|| io::Error::other(format!("{}: no file name", p.display())))?;
    let parent = match p.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    Ok(std::fs::canonicalize(parent)?.join(name))
}

/// Why `r` (resolved) holds shared data, if it does.
fn protected(r: &Path, out: &Path) -> Option<&'static str> {
    if out.starts_with(r) {
        Some("the shared out or above it")
    } else if r.parent() == Some(out) {
        Some("a direct child of the shared out")
    } else if r.parent() == Some(&out.join("regress")) {
        Some("a regress entry")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_run_dirs_and_logs_below_an_entry_go() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!("rsf-rmguard-{}", std::process::id()));
        let out = root.join("out");
        let run = out.join("regress/e/last-w-1");
        std::fs::create_dir_all(&run)?;
        std::fs::write(out.join("regress/e/last-w-1.log"), "")?;
        std::os::unix::fs::symlink(&out, root.join("wt-out"))?;
        let out = std::fs::canonicalize(&out)?;
        for p in [root.clone(), out.clone(), out.join("regress"), out.join("regress/e"), root.join("wt-out/regress/e")] {
            assert!(remove_under(&p, &out).is_err(), "{} must be refused", p.display());
        }
        assert!(out.join("regress/e").is_dir());
        // the link itself sits outside out: removing it leaves its target
        remove_under(&root.join("wt-out"), &out)?;
        assert!(out.join("regress/e").is_dir());
        remove_under(&out.join("regress/e/last-w-1.log"), &out)?;
        remove_under(&run, &out)?;
        assert!(!run.exists() && out.join("regress/e").is_dir());
        std::fs::remove_dir_all(&root)
    }
}
