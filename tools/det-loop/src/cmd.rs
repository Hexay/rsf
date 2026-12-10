//! Running the tools det-loop drives: each one's output goes to a log file, not this terminal.

use std::fs::File;
use std::path::Path;
use std::process::{Command, Stdio};

/// Runs `prog args` with `env`, stdout and stderr to `log`; its exit code (-1 if killed).
pub fn run(prog: &str, args: &[String], env: &[(String, String)], log: &Path) -> Result<i32, String> {
    if let Some(d) = log.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let out = File::create(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let status = Command::new(prog)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .status()
        .map_err(|e| format!("{prog}: {e}"))?;
    Ok(status.code().unwrap_or(-1))
}

/// `prog args`' stdout, trimmed; an error carries its stderr.
pub fn read(prog: &str, args: &[&str]) -> Result<String, String> {
    let o = Command::new(prog).args(args).stdin(Stdio::null()).output().map_err(|e| format!("{prog}: {e}"))?;
    if !o.status.success() {
        return Err(format!("{prog} {}: {}", args.join(" "), String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

/// Writes `text` to `<path>.tmp` and renames it over `path`, so a reader never sees half a file.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{} → {}: {e}", tmp.display(), path.display()))
}

pub fn s(x: impl ToString) -> String {
    x.to_string()
}

/// The last `n` lines of a log, for an error message.
pub fn tail(log: &Path, n: usize) -> String {
    let t = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = t.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}
