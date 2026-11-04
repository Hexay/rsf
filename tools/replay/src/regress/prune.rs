//! Old run outputs in `out/regress/<entry>/`: `last-<pid><tag>/` + `last-<pid><tag>.log`.
//! Keeps the newest `keep` pids per entry and every pid still running.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::STORE;

pub const DEFAULT_KEEP: usize = 3;

/// Removes all but the newest `keep` runs per entry dir (plus live pids); returns paths removed.
pub fn prune_store(keep: usize) -> usize {
    let Ok(rd) = std::fs::read_dir(STORE) else { return 0 };
    rd.filter_map(Result::ok).filter(|d| d.path().is_dir()).map(|d| prune_entry(&d.path(), keep)).sum()
}

fn prune_entry(dir: &Path, keep: usize) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut runs: BTreeMap<u32, (SystemTime, Vec<PathBuf>)> = BTreeMap::new();
    for d in rd.filter_map(Result::ok) {
        let Some(pid) = d.file_name().to_str().and_then(run_pid) else { continue };
        let mtime = d.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        let r = runs.entry(pid).or_insert((mtime, Vec::new()));
        r.0 = r.0.max(mtime);
        r.1.push(d.path());
    }
    let mut order: Vec<_> = runs.into_iter().collect();
    order.sort_by_key(|a| std::cmp::Reverse(a.1.0));
    let mut removed = 0;
    for (pid, (_, paths)) in order.into_iter().skip(keep) {
        if alive(pid) {
            continue;
        }
        for p in paths {
            let r = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            removed += usize::from(r.is_ok());
        }
    }
    removed
}

/// `last-<pid>[tag][.log]` → pid; the legacy `last/`, `last.log` → 0 (no process).
fn run_pid(name: &str) -> Option<u32> {
    if name == "last" || name == "last.log" {
        return Some(0);
    }
    let rest = name.strip_prefix("last-")?;
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn alive(pid: u32) -> bool {
    pid != 0 && (pid == std::process::id() || Path::new(&format!("/proc/{pid}")).exists())
}

#[cfg(test)]
mod tests {
    use super::run_pid;

    #[test]
    fn run_names() {
        assert_eq!(run_pid("last-123"), Some(123));
        assert_eq!(run_pid("last-123-canary.log"), Some(123));
        assert_eq!(run_pid("last"), Some(0));
        assert_eq!(run_pid("tap.jsonl"), None);
    }
}
