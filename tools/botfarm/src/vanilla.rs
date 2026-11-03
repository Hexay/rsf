//! The local staging vanilla server: tools/tap-run.ps1 (builds + deploys the tap mod, boots
//! with loopback auth and the bots as owners, undeploys on exit), console commands typed into
//! its window (tools/vanilla-console.ps1), `server.save`, the mod's live output files.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant, SystemTime};

use crate::config::Config;
use crate::proc;

const IDENTITY: &str = "rsf-botfarm";
/// tap-run.ps1 closes the capture after this many seconds; a run restarts long before.
const FOREVER: &str = "604800";
/// tap-run.sh's web RCON password (loopback-only staging server).
#[cfg(unix)]
const RCON_PASSWORD: &str = "rsf-botfarm";

pub struct Vanilla {
    child: Child,
    pub dir: PathBuf,
    stop: PathBuf,
    server_dir: PathBuf,
    #[cfg_attr(windows, allow(dead_code))]
    rcon_port: u16,
}

#[cfg(windows)]
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(windows)]
fn pwsh(command: &str) -> Command {
    let mut c = Command::new("pwsh");
    c.args(["-NoProfile", "-NonInteractive", "-Command", command]);
    c
}

/// tap-run with loopback auth, the bots as owners, no relay, capturing until `stop` exists.
#[cfg(unix)]
fn tap_run(cfg: &Config, dir: &Path, stop: &Path) -> Command {
    let owners: Vec<String> = cfg.ids().iter().map(u64::to_string).collect();
    let mut c = Command::new("tools/tap-run.sh");
    c.env("SERVER_DIR", &cfg.server_dir)
        .env("CAPTURE_SECONDS", FOREVER)
        .env("TIMEOUT", FOREVER)
        .env("MAX_MB", cfg.tap_mb.to_string())
        .env("RELAY", "0")
        .env("STOP_FILE", stop)
        .env("SEED", cfg.world_seed.to_string())
        .env("SIZE", cfg.world.size.to_string())
        .env("OUT", dir)
        .env("IDENTITY", IDENTITY)
        .env("PORT", cfg.port.to_string())
        .env("LOOPBACK_AUTH", "1")
        .env("RCON_PASSWORD", RCON_PASSWORD)
        .env("OWNERS", owners.join(","));
    if let Some(s) = cfg.world.save {
        c.env("SAVE", s);
    }
    if let Some(p) = &cfg.probes {
        c.env("PROBES", p);
    }
    c
}

#[cfg(windows)]
fn tap_run(cfg: &Config, dir: &Path, stop: &Path) -> Command {
    let owners: Vec<String> = cfg.ids().iter().map(|i| ps_quote(&i.to_string())).collect();
    let p = cfg.port;
    let save = cfg.world.save.map(|s| format!(" -Save {}", ps_quote(s))).unwrap_or_default();
    pwsh(&format!(
        "& tools/tap-run.ps1 -ServerDir {} -CaptureSeconds {FOREVER} -TimeoutSeconds {FOREVER} -MaxMB {} -Relay $false \
         -StopFile {} -Seed {} -Size {}{save} -Out {} -Identity {IDENTITY} -Port {p} -RconPort {} -QueryPort {} \
         -LoopbackAuth -Owners {}",
        ps_quote(&cfg.server_dir.display().to_string()),
        cfg.tap_mb,
        ps_quote(&stop.display().to_string()),
        cfg.world_seed,
        cfg.world.size,
        ps_quote(&dir.display().to_string()),
        p + 1,
        p + 2,
        owners.join(","),
    ))
}

/// PIDs of RustDedicated processes started from `server_dir`'s exe.
#[cfg(unix)]
pub fn running(server_dir: &Path) -> Result<Vec<u32>, String> {
    let Ok(exe) = server_dir.join("RustDedicated").canonicalize() else { return Ok(Vec::new()) };
    let procs = std::fs::read_dir("/proc").map_err(|e| format!("/proc: {e}"))?;
    Ok(procs
        .filter_map(Result::ok)
        .filter_map(|p| p.file_name().to_str()?.parse::<u32>().ok().map(|pid| (pid, p.path())))
        .filter(|(_, p)| std::fs::read_link(p.join("exe")).is_ok_and(|e| e == exe))
        .map(|(pid, _)| pid)
        .collect())
}

#[cfg(windows)]
pub fn running(server_dir: &Path) -> Result<Vec<u32>, String> {
    let exe = server_dir.join("RustDedicated.exe");
    let script = format!(
        "Get-Process RustDedicated -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -eq {} }} | ForEach-Object {{ $_.Id }}",
        ps_quote(&exe.display().to_string())
    );
    let out = pwsh(&script).output().map_err(|e| format!("pwsh: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect())
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl Vanilla {
    /// Boots vanilla number `k` of the run; its tap-run output goes to `<run>/vanilla-<k>/`.
    pub fn boot(cfg: &Config, k: u32) -> Result<Self, String> {
        // The install is shared (other sessions boot it too): wait for it rather than give up.
        let mut waited = false;
        let free = proc::poll(Duration::from_secs(1800), || {
            let free = running(&cfg.server_dir).ok().filter(Vec::is_empty);
            if free.is_none() {
                if !waited {
                    eprintln!(
                        "botfarm: a RustDedicated from {} is running; waiting for it",
                        cfg.server_dir.display()
                    );
                    waited = true;
                }
                std::thread::sleep(Duration::from_secs(10));
            }
            free
        });
        if free.is_none() {
            return Err(format!(
                "a RustDedicated from {} ran for 30 min; not deploying under it",
                cfg.server_dir.display()
            ));
        }
        let dir = cfg.run_dir().join(format!("vanilla-{k}"));
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let dir = std::path::absolute(&dir).map_err(|e| e.to_string())?;
        let stop = dir.join("stop.flag");
        let child = proc::spawn_logged(&mut tap_run(cfg, &dir, &stop), &dir.with_extension("log"))?;
        let mut v = Self {
            child,
            dir,
            stop,
            server_dir: cfg.server_dir.clone(),
            rcon_port: cfg.port + 1,
        };
        v.wait_ready()?;
        Ok(v)
    }

    fn wait_ready(&mut self) -> Result<(), String> {
        let log = self.dir.join("server.log");
        let end = Instant::now() + Duration::from_secs(1200);
        while Instant::now() < end {
            if !self.alive() {
                return Err(format!(
                    "tap-run exited during boot; see {}",
                    self.dir.with_extension("log").display()
                ));
            }
            if std::fs::read_to_string(&log).is_ok_and(|s| s.contains("Server startup complete")) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        Err(format!(
            "no 'Server startup complete' in {} after 20 min",
            log.display()
        ))
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// The mod's live output (`tap.jsonl`, `rand.jsonl`, `coverage.jsonl`).
    pub fn live(&self, name: &str) -> PathBuf {
        self.server_dir
            .join("HarmonyMods")
            .join("rsf-tap")
            .join(name)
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

    /// A console command: web RCON (Linux), typed into the server's window (Windows).
    #[cfg(unix)]
    pub fn console(&self, line: &str) -> Result<(), String> {
        crate::rcon::command(self.rcon_port, RCON_PASSWORD, line).map(drop)
    }

    #[cfg(windows)]
    pub fn console(&self, line: &str) -> Result<(), String> {
        let out = Command::new("pwsh")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-File",
                "tools/vanilla-console.ps1",
                "-ServerDir",
            ])
            .arg(&self.server_dir)
            .arg(line)
            .output()
            .map_err(|e| format!("vanilla-console: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "vanilla-console '{line}': {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }

    /// `server.save`, then the `.sav` copied to `dest` once its size holds still.
    pub fn save_to(&self, dest: &Path) -> Result<(), String> {
        let before = self.identity_file("sav").and_then(|p| mtime(&p));
        self.console("server.save")?;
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
        std::fs::copy(&sav, dest)
            .map_err(|e| format!("{} → {}: {e}", sav.display(), dest.display()))?;
        Ok(())
    }

    /// Stops the server through tap-run's stop file (it undeploys the mod), then drops the full
    /// capture copies it made: the scenarios keep their own slices.
    pub fn stop(mut self) {
        _ = std::fs::write(&self.stop, b"stop");
        let out = proc::wait_until(&mut self.child, Instant::now() + Duration::from_secs(180));
        if out == proc::Outcome::Hung {
            eprintln!("botfarm: tap-run did not exit after its stop file; killed it");
        }
        for f in ["tap.jsonl", "rand.jsonl", "probe.jsonl"] {
            _ = std::fs::remove_file(self.dir.join(f));
        }
    }
}
