//! Old run outputs in `out/regress/<entry>/` (`rundir.rs` names them), whichever worktree wrote
//! them. Keeps the newest `keep` pids per entry, every pid still running and every leased run
//! (`lease.rs`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{STORE, lease, rundir};

pub const DEFAULT_KEEP: usize = 3;

/// Removes all but the newest `keep` runs per entry dir (plus live pids and leases); returns paths removed.
pub fn prune_store(keep: usize) -> usize {
    let Ok(rd) = std::fs::read_dir(STORE) else { return 0 };
    rd.filter_map(Result::ok).filter(|d| d.path().is_dir()).map(|d| prune_entry(&d.path(), keep, SystemTime::now(), alive)).sum()
}

fn prune_entry(dir: &Path, keep: usize, now: SystemTime, alive: fn(u32) -> bool) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut runs: BTreeMap<u32, (SystemTime, Vec<PathBuf>)> = BTreeMap::new();
    for d in rd.filter_map(Result::ok) {
        let Some(pid) = d.file_name().to_str().and_then(rundir::parse).map(|r| r.pid) else { continue };
        let mtime = d.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        let r = runs.entry(pid).or_insert((mtime, Vec::new()));
        r.0 = r.0.max(mtime);
        r.1.push(d.path());
    }
    let mut order: Vec<_> = runs.into_iter().collect();
    order.sort_by_key(|a| std::cmp::Reverse(a.1.0));
    let mut removed = 0;
    for (pid, (_, paths)) in order.into_iter().skip(keep) {
        if alive(pid) || paths.iter().any(|p| lease::held(p, now, alive)) {
            continue;
        }
        for p in paths {
            let r = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            removed += usize::from(r.is_ok());
        }
    }
    removed
}

fn alive(pid: u32) -> bool {
    pid != 0 && (pid == std::process::id() || Path::new(&format!("/proc/{pid}")).exists())
}

#[cfg(test)]
mod tests {
    use std::io::Result;
    use std::time::Duration;

    use super::*;

    /// Pids 1..=9 are dead runs; 7 is the live lease holder.
    fn alive(pid: u32) -> bool {
        pid == 7
    }

    fn touch(f: &Path, at: SystemTime) -> Result<()> {
        std::fs::File::options().write(true).open(f)?.set_modified(at)
    }

    fn run(dir: &Path, pid: u32, lease: Option<(u32, SystemTime)>) -> Result<()> {
        let d = dir.join(format!("last-wt-{pid}"));
        std::fs::create_dir_all(&d)?;
        std::fs::write(d.with_extension("log"), "")?;
        if let Some((holder, at)) = lease {
            let f = d.join(lease::FILE);
            std::fs::write(&f, format!("{holder}\n"))?;
            touch(&f, at)?;
        }
        Ok(())
    }

    fn left(dir: &Path) -> Result<Vec<String>> {
        let mut v: Vec<String> = std::fs::read_dir(dir)?.filter_map(Result::ok).map(|d| d.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        Ok(v)
    }

    struct Tmp(PathBuf);

    impl Tmp {
        fn new(name: &str) -> Result<Self> {
            let p = std::env::temp_dir().join(format!("rsf-prune-{}-{name}", std::process::id()));
            _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p)?;
            Ok(Self(p))
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_a_live_fresh_lease_keeps_its_run_and_log() -> Result<()> {
        let tmp = Tmp::new("lease")?;
        let now = SystemTime::now();
        run(&tmp.0, 1, None)?;
        run(&tmp.0, 2, Some((7, now)))?;
        run(&tmp.0, 3, Some((8, now)))?;
        run(&tmp.0, 4, Some((7, now - lease::TTL - Duration::from_secs(1))))?;
        let removed = prune_entry(&tmp.0, 0, now, alive);
        assert_eq!(left(&tmp.0)?, ["last-wt-2", "last-wt-2.log"]);
        // run 1's, 3's (dead holder) and 4's (stale lease) dir and log
        assert_eq!(removed, 6);
        Ok(())
    }

    #[test]
    fn leased_runs_still_count_toward_keep() -> Result<()> {
        let tmp = Tmp::new("keep")?;
        let now = SystemTime::now();
        run(&tmp.0, 1, None)?;
        run(&tmp.0, 2, Some((7, now)))?;
        // 2 is newest: it fills keep = 1, and 1 goes
        touch(&tmp.0.join("last-wt-2.log"), now + Duration::from_secs(5))?;
        prune_entry(&tmp.0, 1, now, alive);
        assert_eq!(left(&tmp.0)?, ["last-wt-2", "last-wt-2.log"]);
        Ok(())
    }
}
