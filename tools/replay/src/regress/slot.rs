//! `regress run` outside the gate (no [`GATE_ENV`]: no `tools/locked.sh gate` ancestor) waits for the one
//! filtered replay slot, [`LOCK`], and runs at most [`FILTERED_JOBS`] replays at once. Gate -j 6 plus one
//! filtered replay fits the scope's MemoryHigh beside a local rsf_server rustc at p90 replay PSS; two don't
//! (research/speed/agent-time.md § Replay memory).

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

const DEFAULT_JOBS: usize = 4;

/// Exported by `tools/locked.sh gate` to the command it runs under the gate.
pub const GATE_ENV: &str = "RSF_GATE_HELD";
pub const LOCK: &str = "out/.replay-filtered.lock";
pub const FILTERED_JOBS: usize = 1;

/// The filtered slot while held (`None`: under the gate, no slot needed).
pub struct Slot {
    _held: Option<File>,
}

/// The run's job count from `-j` (`None`: not given) and its slot: under the gate (`held`) `-j` as given;
/// otherwise blocks until `lock` is free and caps the jobs at [`FILTERED_JOBS`].
pub fn take(j: Option<usize>, held: bool, lock: &Path) -> Result<(usize, Slot), String> {
    if held {
        return Ok((j.unwrap_or(DEFAULT_JOBS).max(1), Slot { _held: None }));
    }
    let f = OpenOptions::new().create(true).truncate(false).write(true).open(lock).map_err(|e| format!("{}: {e}", lock.display()))?;
    match f.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            eprintln!("regress: waiting for the filtered replay slot ({}; under tools/locked.sh gate no slot is needed)", lock.display());
            f.lock().map_err(|e| format!("{}: {e}", lock.display()))?;
        }
        Err(TryLockError::Error(e)) => return Err(format!("{}: {e}", lock.display())),
    }
    Ok((j.unwrap_or(FILTERED_JOBS).clamp(1, FILTERED_JOBS), Slot { _held: Some(f) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn free(lock: &Path) -> Result<bool, String> {
        match File::open(lock).map_err(|e| e.to_string())?.try_lock() {
            Ok(()) => Ok(true),
            Err(TryLockError::WouldBlock) => Ok(false),
            Err(TryLockError::Error(e)) => Err(e.to_string()),
        }
    }

    #[test]
    fn outside_the_gate_a_run_holds_the_filtered_lock_and_caps_jobs() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("rsf-slot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let lock = dir.join("filtered.lock");
        let (jobs, slot) = take(Some(6), false, &lock)?;
        assert_eq!(jobs, FILTERED_JOBS, "-j 6 capped");
        assert!(!free(&lock)?, "held while the run lives");
        drop(slot);
        assert!(free(&lock)?, "released with the run");
        assert_eq!(take(None, false, &lock)?.0, FILTERED_JOBS);
        let (jobs, _gate) = take(Some(6), true, &lock)?;
        assert_eq!(jobs, 6, "under the gate -j is as given");
        assert!(free(&lock)?, "the gate takes no filtered slot");
        assert_eq!(take(None, true, &lock)?.0, DEFAULT_JOBS);
        _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
