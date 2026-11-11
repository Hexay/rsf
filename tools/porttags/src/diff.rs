//! git plumbing: the changed files of `base..head` (or the working tree) with their hunk line
//! ranges on each side.

use std::process::Command;

pub fn git(args: &[&str]) -> Result<String, String> {
    let out = Command::new("git").args(args).output().map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `path` at `rev`, or in the working tree with `None`; `None` when absent there.
pub fn content(rev: Option<&str>, path: &str) -> Option<String> {
    match rev {
        Some(r) => git(&["show", &format!("{r}:{path}")]).ok(),
        None => std::fs::read_to_string(path).ok(),
    }
}

/// Inclusive 1-based line ranges.
pub type Ranges = Vec<(usize, usize)>;

#[derive(Debug, Default, Clone)]
pub struct Change {
    pub old: Option<String>,
    pub new: Option<String>,
    pub old_ranges: Ranges,
    pub new_ranges: Ranges,
}

impl Change {
    /// No hunks (a rename, mode change or binary): the whole file counts as changed.
    pub fn whole(&self) -> bool {
        self.old_ranges.is_empty() && self.new_ranges.is_empty()
    }
}

/// `git diff base [head]`, plus untracked files when diffing the working tree.
pub fn changes(base: &str, head: Option<&str>) -> Result<Vec<Change>, String> {
    let mut args = vec!["diff", "-U0", "--no-color", "--no-ext-diff", "--find-renames", base];
    args.extend(head);
    let mut out = parse(&git(&args)?);
    if head.is_none() {
        for p in git(&["ls-files", "-o", "--exclude-standard"])?.lines() {
            out.push(Change { new: Some(p.to_owned()), ..Change::default() });
        }
    }
    Ok(out)
}

pub fn parse(diff: &str) -> Vec<Change> {
    let mut out: Vec<Change> = Vec::new();
    for l in diff.lines() {
        if let Some(rest) = l.strip_prefix("diff --git a/") {
            let (a, b) = rest.split_once(" b/").unwrap_or((rest, rest));
            out.push(Change { old: Some(a.to_owned()), new: Some(b.to_owned()), ..Change::default() });
            continue;
        }
        let Some(c) = out.last_mut() else { continue };
        if l == "--- /dev/null" {
            c.old = None;
        } else if l == "+++ /dev/null" {
            c.new = None;
        } else if let Some(h) = l.strip_prefix("@@ -") {
            let mut it = h.split_whitespace();
            let (Some(o), Some(n)) = (it.next(), it.next()) else { continue };
            if let Some(r) = range(o) {
                c.old_ranges.push(r);
            }
            if let Some(r) = range(n.trim_start_matches('+')) {
                c.new_ranges.push(r);
            }
        }
    }
    out
}

/// `a,b` / `a` → `(a, a+b-1)`; `None` for an empty side (`b` = 0).
fn range(s: &str) -> Option<(usize, usize)> {
    let (a, b) = s.split_once(',').unwrap_or((s, "1"));
    let (a, b): (usize, usize) = (a.parse().ok()?, b.parse().ok()?);
    (b > 0).then(|| (a, a + b - 1))
}
