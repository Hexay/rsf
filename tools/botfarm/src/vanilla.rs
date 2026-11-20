//! The local staging vanilla server's process: tools/tap-run.ps1 (builds + deploys the tap mod,
//! boots with loopback auth and the bots as owners, undeploys on exit). What a running server
//! offers (console, save, live files) is its [`Handle`], which `Vanilla` derefs to.

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use crate::config::Config;
#[cfg(unix)]
use crate::handle::RCON_PASSWORD;
use crate::handle::{Handle, IDENTITY};
use crate::proc;

/// tap-run.ps1 closes the capture after this many seconds; a run restarts long before.
const FOREVER: &str = "604800";

/// Longest wait past "Server startup complete" for a loaded save's post-load invokes
/// (`rsf.postload`, tools/tap/src/PostLoad.cs) to drain before a window may open: they would
/// otherwise land in the first window, which a replay loading `window.sav` cannot reproduce
/// (BOTFARM-RUN.md § What one run does).
const POST_LOAD_SETTLE: Duration = Duration::from_secs(15);

pub struct Vanilla {
    child: Child,
    h: Handle,
}

impl std::ops::Deref for Vanilla {
    type Target = Handle;
    fn deref(&self) -> &Handle {
        &self.h
    }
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
    if let Some(s) = cfg.boot_save() {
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
    let save = cfg.boot_save().map(|s| format!(" -Save {}", ps_quote(&s.display().to_string()))).unwrap_or_default();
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

/// Waits (up to 30 min) until no RustDedicated from the install runs: other sessions boot it too.
pub fn wait_idle(cfg: &Config) -> Result<(), String> {
    let mut waited = false;
    let free = proc::poll(Duration::from_secs(1800), || {
        let free = running(&cfg.server_dir).ok().filter(Vec::is_empty);
        if free.is_none() {
            if !waited {
                eprintln!("botfarm: a RustDedicated from {} is running; waiting for it", cfg.server_dir.display());
                waited = true;
            }
            std::thread::sleep(Duration::from_secs(10));
        }
        free
    });
    free.map(drop).ok_or_else(|| {
        format!("a RustDedicated from {} ran for 30 min; not deploying under it", cfg.server_dir.display())
    })
}

impl Vanilla {
    /// Boots vanilla number `k` of the run; its tap-run output goes to `<run>/vanilla-<k>/`.
    pub fn boot(cfg: &Config, k: u32) -> Result<Self, String> {
        wait_idle(cfg)?;
        Self::start(cfg, &cfg.run_dir().join(format!("vanilla-{k}")), |_| {})
    }

    /// Spawns tap-run into `dir` (`tweak` adjusts its command) and waits for the server's startup.
    pub fn start(cfg: &Config, dir: &Path, tweak: impl FnOnce(&mut Command)) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let dir = std::path::absolute(dir).map_err(|e| e.to_string())?;
        let stop = dir.join("stop.flag");
        // A reused dir (repro) still holds the last boot's "Server startup complete".
        for stale in [&dir.join("server.log"), &stop] {
            _ = std::fs::remove_file(stale);
        }
        let mut cmd = tap_run(cfg, &dir, &stop);
        tweak(&mut cmd);
        let child = proc::spawn_logged(&mut cmd, &dir.with_extension("log"))?;
        let h = Handle { dir, stop, server_dir: cfg.server_dir.clone(), rcon_port: cfg.port + 1 };
        let mut v = Self { child, h };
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
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            if text.contains("Server startup complete") {
                self.wait_post_load();
                return match self.alive() {
                    true => Ok(()),
                    false => Err(format!("tap-run exited after boot; see {}", self.dir.with_extension("log").display())),
                };
            }
            // A taken port hangs the server after this line instead of exiting.
            if text.contains("SocketException: Address already in use") {
                _ = std::fs::write(&self.stop, b"stop");
                return Err(format!("port {} (+1, +2) in use; see {}", self.rcon_port - 1, log.display()));
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        Err(format!(
            "no 'Server startup complete' in {} after 20 min",
            log.display()
        ))
    }

    /// Polls `rsf.postload` until nothing post-load is pending, at most [`POST_LOAD_SETTLE`]
    /// (the whole of it when the console cannot answer, e.g. Windows' vanilla-console).
    fn wait_post_load(&self) {
        let t0 = Instant::now();
        let mut last = String::new();
        // 0.5 s apart: web RCON resets a burst of connections (rcon.rs).
        let drained = loop {
            let r = self.console("rsf.postload").unwrap_or_else(|e| e);
            if r != last {
                eprintln!("botfarm: {:.1} s after startup: {}", t0.elapsed().as_secs_f64(), r.trim());
                last = r;
            }
            if last.contains("rsf.postload pending 0 ") {
                break true;
            }
            if t0.elapsed() >= POST_LOAD_SETTLE {
                break false;
            }
            std::thread::sleep(Duration::from_millis(500));
        };
        let s = t0.elapsed().as_secs_f64();
        match drained {
            true => eprintln!("botfarm: post-load work done {s:.1} s after startup"),
            false => eprintln!("botfarm: post-load work not done after {s:.1} s, going on: {}", last.trim()),
        }
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// tap-run's pid and the handle; the server outlives this process.
    pub fn detach(self) -> (u32, Handle) {
        (self.child.id(), self.h)
    }

    /// Stops the server through tap-run's stop file (it undeploys the mod), then drops the full
    /// capture copies it made: the scenarios keep their own slices.
    pub fn stop(mut self) {
        _ = std::fs::write(&self.stop, b"stop");
        let out = proc::wait_until(&mut self.child, Instant::now() + Duration::from_secs(180));
        if out == proc::Outcome::Hung {
            eprintln!("botfarm: tap-run did not exit after its stop file; killed it");
        }
        for f in ["tap.jsonl", "rand.jsonl", "probe.jsonl", "watch.jsonl"] {
            _ = std::fs::remove_file(self.dir.join(f));
        }
    }
}
