//! The per-entry replay child: which image it runs and its bounded wait.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus};
use std::time::{Duration, Instant};

/// The image this process runs. Gotcha: a rebuild relinks `target/sim/replay` mid-run, after which
/// `current_exe()` is "… (deleted)" and every later spawn fails ENOENT; `/proc/self/exe` still execs.
pub fn self_exe() -> Result<PathBuf, String> {
    if cfg!(target_os = "linux") {
        return Ok(PathBuf::from("/proc/self/exe"));
    }
    std::env::current_exe().map_err(|err| err.to_string())
}

/// `None` when `child` was still running at `limit` (it is killed then, after its thread states
/// are appended to `log`).
pub fn wait_bounded(child: &mut Child, limit: Duration, log: &Path) -> std::io::Result<Option<ExitStatus>> {
    let end = Instant::now() + limit;
    loop {
        if let Some(s) = child.try_wait()? {
            return Ok(Some(s));
        }
        if Instant::now() >= end {
            append_thread_states(child.id(), log);
            _ = child.kill();
            _ = child.wait();
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A hung replay's threads (state + kernel wait channel), child pids and its cgroup's memory
/// pressure: tells a deadlock (all S on futex) from reclaim stalls (D) or a waited-on child.
fn append_thread_states(pid: u32, log: &Path) {
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let mut out = format!("\nregress: timeout, pid {pid} threads:\n");
    let tasks = std::fs::read_dir(format!("/proc/{pid}/task")).into_iter().flatten().filter_map(Result::ok);
    for t in tasks {
        let t = t.path();
        let stat = read(&t.join("stat"));
        let state = stat.rsplit_once(") ").and_then(|(_, rest)| rest.get(..1)).unwrap_or("?");
        _ = writeln!(
            out,
            "  {} {} {state} wchan={} children=[{}]",
            t.file_name().unwrap_or_default().to_string_lossy(),
            read(&t.join("comm")).trim(),
            read(&t.join("wchan")).trim(),
            read(&t.join("children")).trim()
        );
    }
    let cg = read(Path::new(&format!("/proc/{pid}/cgroup")));
    if let Some(cg) = cg.trim().strip_prefix("0::") {
        let dir = PathBuf::from(format!("/sys/fs/cgroup{cg}"));
        _ = writeln!(
            out,
            "  cgroup {cg} memory.pressure: {} swap {}/{}",
            read(&dir.join("memory.pressure")).replace('\n', "; "),
            read(&dir.join("memory.swap.current")).trim(),
            read(&dir.join("memory.swap.max")).trim()
        );
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(log) {
        _ = std::io::Write::write_all(&mut f, out.as_bytes());
    }
}
