//! Leases on run dirs: a comparison that reads or copies run dirs after its `regress run` exited
//! (tools/ab-bytes.sh, det-twice.sh, regress-keep.sh) holds them against every other run's prune.
//! `RSF_REGRESS_LEASE=<pid>` makes the run write `<run>/.lease` = that pid as it creates each dir;
//! prune keeps a run while its lease names a live pid and is younger than [`TTL`] (a reused pid or a
//! hung holder). Release: remove the file, or let the holder exit.

use std::path::Path;
use std::time::{Duration, SystemTime};

pub const FILE: &str = ".lease";
pub const ENV: &str = "RSF_REGRESS_LEASE";
/// A full two-sided ab-bytes over every entry takes a few hours.
pub const TTL: Duration = Duration::from_secs(24 * 3600);

/// The run's lease, when `RSF_REGRESS_LEASE` names a holder.
pub fn take(run: &Path) -> Result<(), String> {
    let Ok(holder) = std::env::var(ENV) else { return Ok(()) };
    let pid: u32 = holder.trim().parse().map_err(|e| format!("{ENV}={holder}: {e}"))?;
    let f = run.join(FILE);
    std::fs::write(&f, format!("{pid}\n")).map_err(|e| format!("{}: {e}", f.display()))
}

/// Whether `path` (a run dir; its `.log` sibling has none) holds a live lease at `now`.
pub fn held(path: &Path, now: SystemTime, alive: impl Fn(u32) -> bool) -> bool {
    let f = path.join(FILE);
    let Ok(text) = std::fs::read_to_string(&f) else { return false };
    let fresh = f.metadata().and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).unwrap_or_default() < TTL);
    fresh && text.trim().parse().is_ok_and(alive)
}
