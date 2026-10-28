//! Child processes with a deadline; stdout and stderr go to a log file.

use std::fs::File;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Exited(i32),
    /// Killed at the deadline.
    Hung,
    Failed(String),
}

impl Outcome {
    pub fn code(&self) -> Option<i32> {
        match self {
            Self::Exited(c) => Some(*c),
            _ => None,
        }
    }
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exited(c) => write!(f, "exit {c}"),
            Self::Hung => f.write_str("hung (killed at the deadline)"),
            Self::Failed(e) => write!(f, "failed: {e}"),
        }
    }
}

pub fn spawn_logged(cmd: &mut Command, log: &Path) -> Result<Child, String> {
    let out = File::create(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    cmd.stdin(Stdio::null()).stdout(out).stderr(err).spawn().map_err(|e| format!("{cmd:?}: {e}"))
}

/// Waits for `child` until `deadline`, killing it then.
pub fn wait_until(child: &mut Child, deadline: Instant) -> Outcome {
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return Outcome::Exited(s.code().unwrap_or(-1)),
            Ok(None) if Instant::now() >= deadline => {
                _ = child.kill();
                _ = child.wait();
                return Outcome::Hung;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => return Outcome::Failed(e.to_string()),
        }
    }
}

pub fn run_logged(cmd: &mut Command, log: &Path, timeout: Duration) -> Outcome {
    match spawn_logged(cmd, log) {
        Ok(mut child) => wait_until(&mut child, Instant::now() + timeout),
        Err(e) => Outcome::Failed(e),
    }
}

/// Polls `f` every 250 ms until it returns `Some` or `timeout` passes.
pub fn poll<T>(timeout: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + timeout;
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
