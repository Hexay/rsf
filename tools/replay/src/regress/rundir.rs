//! Regress run dirs: `out/regress/<entry>/last-<worktree>-<pid><tag>/` + `.log`, `<worktree>` being
//! the basename of the cwd the run started in. `out/` is shared by every worktree, so "the newest
//! run" is always the caller's own ([`newest_own`]); a path argument names it as
//! `out/regress/<entry>/mine` ([`resolve`]). Older binaries wrote `last-<pid><tag>` (no owner).

use std::path::{Path, PathBuf};

/// The path component standing for the caller's newest run of the entry dir before it.
pub const MINE: &str = "mine";

/// This checkout's name: the cwd's basename (tools run from the checkout root).
pub fn worktree() -> String {
    std::env::current_dir().ok().and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "unknown".into())
}

/// This process's run dir name, `tag` = "" or `-canary`.
pub fn name(tag: &str) -> String {
    format!("last-{}-{}{tag}", worktree(), std::process::id())
}

#[derive(Debug, PartialEq)]
pub struct Run<'a> {
    pub owner: Option<&'a str>,
    pub pid: u32,
    pub tag: &'a str,
}

/// `last-[<owner>-]<pid>[tag][.log]`; the legacy `last/`, `last.log` → pid 0. The pid is the last
/// all-digit `-` segment, so owners and tags may hold `-`.
pub fn parse(name: &str) -> Option<Run<'_>> {
    let name = name.strip_suffix(".log").unwrap_or(name);
    if name == "last" {
        return Some(Run { owner: None, pid: 0, tag: "" });
    }
    let rest = name.strip_prefix("last-")?;
    let (mut at, mut pid) = (0, None);
    for seg in rest.split('-') {
        if !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_digit()) {
            pid = Some((at, at + seg.len()));
        }
        at += seg.len() + 1;
    }
    let (a, b) = pid?;
    Some(Run { owner: (a > 0).then(|| &rest[..a - 1]), pid: rest[a..b].parse().ok()?, tag: &rest[b..] })
}

/// The caller's newest plain run under `store` with a report.json, or its tools/retry.sh
/// `retry-<worktree>`. Never another worktree's: none of ours is an error.
pub fn newest_own(store: &Path) -> Result<PathBuf, String> {
    let me = worktree();
    let retry = format!("retry-{me}");
    let own = |n: &str| n == retry || (!n.ends_with(".log") && parse(n).is_some_and(|r| r.owner == Some(me.as_str()) && r.tag.is_empty()));
    let rd = std::fs::read_dir(store).map_err(|e| format!("{}: {e}", store.display()))?;
    rd.filter_map(Result::ok)
        .filter(|d| own(&d.file_name().to_string_lossy()) && d.path().join("report.json").is_file())
        .max_by_key(|d| d.path().join("report.json").metadata().and_then(|m| m.modified()).ok())
        .map(|d| d.path())
        .ok_or_else(|| format!("no run in {} from worktree {me} (other worktrees' runs are never picked): `replay regress run --fresh <entry>` from this checkout, or pass a run dir", store.display()))
}

/// `arg` with its first `mine` component that does not exist on disk replaced by [`newest_own`]
/// of the dir before it (`out/regress/<e>/mine/report.json`); any other path as given.
pub fn resolve(arg: &str) -> Result<String, String> {
    let p = Path::new(arg);
    if p.exists() {
        return Ok(arg.to_owned());
    }
    let mut head = PathBuf::new();
    let mut comps = p.components();
    while let Some(c) = comps.next() {
        if c.as_os_str() == MINE && !head.join(MINE).exists() {
            let run = newest_own(if head.as_os_str().is_empty() { Path::new(".") } else { &head })?;
            let rest = comps.as_path();
            return Ok(if rest.as_os_str().is_empty() { run } else { run.join(rest) }.display().to_string());
        }
        head.push(c);
    }
    Ok(arg.to_owned())
}

/// [`resolve`] over a tool's positional arguments.
pub fn resolve_all(args: Vec<String>) -> Result<Vec<String>, String> {
    args.iter().map(|a| resolve(a)).collect()
}

/// `replay regress mine <entry>`: prints the caller's newest run dir of the entry.
pub fn print_own(args: &[String]) -> Result<(), String> {
    let [name] = args else { return Err("usage: replay regress mine <entry>".into()) };
    println!("{}", newest_own(&super::entry::store(name))?.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Run, parse};

    #[test]
    fn run_names() {
        let run = |owner, pid, tag| Some(Run { owner, pid, tag });
        assert_eq!(parse("last-123"), run(None, 123, ""));
        assert_eq!(parse("last-123-canary.log"), run(None, 123, "-canary"));
        assert_eq!(parse("last-rf-a-2-77"), run(Some("rf-a-2"), 77, ""));
        assert_eq!(parse("last-rustframework-9-canary.log"), run(Some("rustframework"), 9, "-canary"));
        assert_eq!(parse("last"), run(None, 0, ""));
        assert_eq!(parse("tap.jsonl"), None);
        assert_eq!(parse("last-rf-x"), None);
    }
}
