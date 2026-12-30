//! A running staging vanilla without its process: console commands (web RCON on Linux, typed
//! into its window via tools/vanilla-console.ps1 on Windows), `server.save`, the mod's live
//! output files. Serializable, so `botfarm repro` reattaches to a server an earlier call booted.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::proc;

pub const IDENTITY: &str = "rsf-botfarm";
/// tap-run.sh's web RCON password (loopback-only staging server).
#[cfg(unix)]
pub const RCON_PASSWORD: &str = "rsf-botfarm";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Handle {
    /// tap-run's output dir (`server.log`, the world's `.map` copy).
    pub dir: PathBuf,
    /// tap-run stops the server when this file appears.
    pub stop: PathBuf,
    pub server_dir: PathBuf,
    #[cfg_attr(windows, allow(dead_code))]
    pub rcon_port: u16,
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl Handle {
    /// The mod's live output (`tap.jsonl`, `rand.jsonl`, `coverage.jsonl`).
    pub fn live(&self, name: &str) -> PathBuf {
        self.server_dir.join("HarmonyMods").join("rsf-tap").join(name)
    }

    fn identity_file(&self, ext: &str) -> Option<PathBuf> {
        let dir = self.server_dir.join("server").join(IDENTITY);
        std::fs::read_dir(dir)
            .ok()?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == ext))
            .max_by_key(|p| mtime(p))
    }

    /// The world's `.map` (to replay against).
    pub fn map(&self) -> Option<PathBuf> {
        self.identity_file("map")
    }

    #[cfg(unix)]
    pub fn console(&self, line: &str) -> Result<String, String> {
        crate::rcon::command(self.rcon_port, RCON_PASSWORD, line)
    }

    /// [`Self::console`] for a command that logs before returning (rcon.rs `command_until`).
    #[cfg(unix)]
    pub fn console_until(&self, line: &str, done: impl Fn(&str) -> bool, timeout: std::time::Duration) -> Result<String, String> {
        crate::rcon::command_until(self.rcon_port, RCON_PASSWORD, line, done, timeout)
    }

    /// Several lines over one RCON connection (see rcon.rs on bursts).
    #[cfg(unix)]
    pub fn console_batch(&self, lines: &[String]) -> Result<Vec<String>, String> {
        crate::rcon::commands(self.rcon_port, RCON_PASSWORD, lines)
    }

    #[cfg(windows)]
    pub fn console(&self, line: &str) -> Result<String, String> {
        let out = std::process::Command::new("pwsh")
            .args(["-NoProfile", "-NonInteractive", "-File", "tools/vanilla-console.ps1", "-ServerDir"])
            .arg(&self.server_dir)
            .arg(line)
            .output()
            .map_err(|e| format!("vanilla-console: {e}"))?;
        if !out.status.success() {
            return Err(format!("vanilla-console '{line}': {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(String::new())
    }

    /// `server.save`, then the `.sav` copied to `dest` once its size holds still.
    pub fn save_to(&self, dest: &Path) -> Result<(), String> {
        self.save_after(&[], dest)
    }

    /// [`Self::save_to`] with `pre` run first on the same RCON connection (a separate one right
    /// before resets: rcon.rs).
    pub fn save_after(&self, pre: &[&str], dest: &Path) -> Result<(), String> {
        self.save_around(pre, &[], dest)
    }

    /// [`Self::save_after`] with `post` sent right after `server.save`'s reply, before the copy
    /// (vanilla's `server.save` serializes and writes within its frame: `SaveRestore.Save(AndWait)`).
    pub fn save_around(&self, pre: &[&str], post: &[&str], dest: &Path) -> Result<(), String> {
        let before = self.identity_file("sav").and_then(|p| mtime(&p));
        let lines: Vec<String> = pre.iter().copied().chain(["server.save"]).chain(post.iter().copied()).map(String::from).collect();
        #[cfg(unix)]
        self.console_batch(&lines)?;
        #[cfg(windows)]
        for l in &lines {
            self.console(l)?;
        }
        let mut last = None;
        let sav = proc::poll(Duration::from_secs(120), || {
            let p = self.identity_file("sav")?;
            let m = mtime(&p)?;
            if before.is_some_and(|b| m <= b) {
                return None;
            }
            let len = std::fs::metadata(&p).ok()?.len();
            let stable = last == Some((m, len));
            last = Some((m, len));
            stable.then_some(p)
        })
        .ok_or("server.save wrote no new .sav within 120 s")?;
        std::fs::copy(&sav, dest).map_err(|e| format!("{} → {}: {e}", sav.display(), dest.display()))?;
        Ok(())
    }

    /// The identity's `.navmesh` (vanilla's, built at boot) copied beside `dest_sav` as
    /// `window.navmesh`: live-animal replays path on it (replay regress `WINDOW_NAVMESH`).
    pub fn copy_navmesh(&self, dest_sav: &Path) -> Result<(), String> {
        let Some(src) = self.identity_file("navmesh") else { return Ok(()) };
        let dest = dest_sav.with_file_name("window.navmesh");
        std::fs::copy(&src, &dest).map(drop).map_err(|e| format!("{} → {}: {e}", src.display(), dest.display()))
    }

    /// The clan database (`clans.289.db` and its WAL; vanilla keeps clans out of the save) copied
    /// beside `dest_sav` as `window.clans.db[-wal]`, which the replay seeds ours with. Absent
    /// before the clan system first opened it.
    pub fn copy_clans(&self, dest_sav: &Path) -> Result<(), String> {
        self.copy_db("clans.289.db", &dest_sav.with_file_name("window.clans.db"))
    }

    /// What the players have learned (`player.blueprints.18.db`), likewise as `window.blueprints.db`.
    pub fn copy_blueprints(&self, dest_sav: &Path) -> Result<(), String> {
        self.copy_db("player.blueprints.18.db", &dest_sav.with_file_name("window.blueprints.db"))
    }

    /// The uploaded pictures and sounds (`sv.files.289.db`), likewise as `window.files.db`.
    pub fn copy_files(&self, dest_sav: &Path) -> Result<(), String> {
        self.copy_db("sv.files.289.db", &dest_sav.with_file_name("window.files.db"))
    }

    /// The pictures in the `serveremoji` folder, as `window.emoji.<file>`.
    pub fn copy_emoji(&self, dest_sav: &Path) -> Result<(), String> {
        let Ok(files) = std::fs::read_dir(self.server_dir.join("server").join(IDENTITY).join("serveremoji")) else { return Ok(()) };
        for file in files.flatten().filter(|f| f.path().is_file()) {
            let dest = dest_sav.with_file_name(format!("window.emoji.{}", file.file_name().to_string_lossy()));
            std::fs::copy(file.path(), &dest).map_err(|e| format!("{} → {}: {e}", file.path().display(), dest.display()))?;
        }
        Ok(())
    }

    fn copy_db(&self, name: &str, dest: &Path) -> Result<(), String> {
        let src = self.server_dir.join("server").join(IDENTITY).join(name);
        for suffix in ["", "-wal"] {
            let from = PathBuf::from(format!("{}{suffix}", src.display()));
            if from.is_file() {
                let to = PathBuf::from(format!("{}{suffix}", dest.display()));
                std::fs::copy(&from, &to).map_err(|e| format!("{} → {}: {e}", from.display(), to.display()))?;
            }
        }
        Ok(())
    }
}
