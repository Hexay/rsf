//! The installs the farm's vanillas run from (`--vanillas N`): lane 0 uses `--server-dir` when
//! it is free, else `<server-dir>-farm0`; lane `i` uses `<server-dir>-farm<i>`, a reflink copy
//! (btrfs: instant, shares every extent) made on first use. One server per install, since tap-run
//! deploys the mod into it; each lane holds its install's lock while it runs.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{proc, vanilla};

/// The main install's lock, shared with `botfarm repro` users (docs/net/REPRO.md).
const MAIN_LOCK: &str = "out/botfarm/repro.lock";

/// Lane `i`'s install, its port slot (0 = the main install's `--port`, which `botfarm repro`
/// uses too; clone `farm<i>` = i + 1) and its held lock.
pub fn claim(main: &Path, i: u32, stop: &Path) -> Result<(PathBuf, u32, File), String> {
    if i == 0 && vanilla::running(main).is_ok_and(|p| p.is_empty()) {
        let f = open(&lock_path(main, main))?;
        if f.try_lock().is_ok() {
            return Ok((main.to_path_buf(), 0, f));
        }
    }
    let dir = clone_of(main, i)?;
    let f = lock(&dir, main, stop)?;
    Ok((dir, i + 1, f))
}

/// `<main>-farm<i>`, cloned from `main` unless it exists.
fn clone_of(main: &Path, i: u32) -> Result<PathBuf, String> {
    let dir = PathBuf::from(format!("{}-farm{i}", main.display()));
    if dir.join("RustDedicated").exists() {
        return Ok(dir);
    }
    if !cfg!(target_os = "linux") {
        return Err("a second install needs Linux (reflink clones)".into());
    }
    // A copy cut short must not pass for an install: copy beside it, then rename.
    let tmp = PathBuf::from(format!("{}.partial", dir.display()));
    _ = std::fs::remove_dir_all(&tmp);
    let out = std::process::Command::new("cp")
        .args(["-a", "--reflink=always"])
        .arg(main)
        .arg(&tmp)
        .output()
        .map_err(|e| format!("cp: {e}"))?;
    if !out.status.success() {
        _ = std::fs::remove_dir_all(&tmp);
        return Err(format!("cp --reflink {} → {}: {}", main.display(), tmp.display(), String::from_utf8_lossy(&out.stderr).trim()));
    }
    std::fs::rename(&tmp, &dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    eprintln!("botfarm: cloned {} → {}", main.display(), dir.display());
    Ok(dir)
}

/// The main install's is [`MAIN_LOCK`], a clone's `<clone>.lock` beside it.
fn lock_path(install: &Path, main: &Path) -> PathBuf {
    if install == main { PathBuf::from(MAIN_LOCK) } else { PathBuf::from(format!("{}.lock", install.display())) }
}

fn open(path: &Path) -> Result<File, String> {
    if let Some(p) = path.parent() {
        _ = std::fs::create_dir_all(p);
    }
    File::options().create(true).truncate(false).write(true).open(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Waits (up to 30 min, or until `stop` appears) for the exclusive lock on `install`.
fn lock(install: &Path, main: &Path, stop: &Path) -> Result<File, String> {
    let path = lock_path(install, main);
    let f = open(&path)?;
    let mut waited = false;
    proc::poll(Duration::from_secs(1800), || match f.try_lock() {
        Ok(()) => Some(Ok(())),
        Err(_) if stop.exists() => Some(Err(format!("stopped while waiting for {}", path.display()))),
        Err(_) => {
            if !waited {
                eprintln!("botfarm: {} is held; waiting for it", path.display());
                waited = true;
            }
            std::thread::sleep(Duration::from_secs(5));
            None
        }
    })
    .ok_or_else(|| format!("{} held for 30 min", path.display()))??;
    Ok(f)
}
