//! One lane of a run: a vanilla on its own install and ports playing scenarios one after
//! another; each played scenario's replay is handed to a background thread (at most
//! [`crate::farm::REPLAY_SLOTS`] at once) so the lane plays on meanwhile.

use std::path::{Path, PathBuf};
use std::thread::Scope;

use crate::config::Config;
use crate::farm::Farm;
use crate::vanilla::Vanilla;
use crate::{capture, handle, install, land, proc, scenario};

/// Boot attempts in a row before the lane gives up.
const BOOT_TRIES: u32 = 3;

struct Server {
    v: Vanilla,
    k: u32,
    map: Option<PathBuf>,
    rallies: Option<PathBuf>,
    /// Wall seconds the boot took, charged to the next scenario.
    boot_s: f64,
}

/// Boots the lane's next vanilla and keeps a copy of its `.map` for the replays.
fn boot(farm: &Farm, cfg: &Config) -> Result<Server, String> {
    let started = std::time::Instant::now();
    let k = farm.take_vanilla();
    let v = Vanilla::boot(cfg, k)?;
    let (map, rallies) = {
        // Lanes booting together would both compute the rally file.
        let _g = farm.rallies.lock().unwrap_or_else(|e| e.into_inner());
        world_files(cfg, &v)
    };
    let boot_s = started.elapsed().as_secs_f64();
    Ok(Server { v, k, map, rallies, boot_s })
}

/// The booted world's `.map`, copied beside tap-run's output, and its rally spots.
pub fn world_files(cfg: &Config, v: &handle::Handle) -> (Option<PathBuf>, Option<PathBuf>) {
    let map = v.map().and_then(|m| {
        // The server reads the seed and size from the file name.
        let dest = v.dir.join(m.file_name()?);
        std::fs::copy(&m, &dest).ok().map(|_| dest)
    });
    if map.is_none() {
        eprintln!("botfarm: no .map in the identity; replays use their default world");
    }
    let rallies = map.as_deref().and_then(|m| rallies(cfg, m));
    (map, rallies)
}

/// The map's rally spots (`rsf-client rallies`), computed once per map and collider bake under
/// the farm's root.
fn rallies(cfg: &Config, map: &Path) -> Option<PathBuf> {
    let out = cfg.root.join(format!("rallies-{}.json", map.file_stem()?.to_string_lossy()));
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if modified(&out).is_some_and(|o| modified(&cfg.colliders).is_none_or(|c| c <= o)) {
        return Some(out);
    }
    let mut cmd = std::process::Command::new(cfg.exe("rsf-client"));
    cmd.arg("rallies").arg("--map").arg(map).arg("--colliders").arg(&cfg.colliders).arg("--out").arg(&out);
    let log = cfg.run_dir().join("rallies.log");
    match proc::run_logged(&mut cmd, &log, std::time::Duration::from_secs(600)) {
        proc::Outcome::Exited(0) => Some(out),
        o => {
            eprintln!("botfarm: rallies {o} (see {}); bots pick spots near their spawn", log.display());
            None
        }
    }
}

fn reboot(farm: &Farm, cfg: &Config) -> Result<Server, String> {
    let mut last = String::new();
    for _ in 0..BOOT_TRIES {
        if cfg.stop_file.exists() {
            return Err("stopped".into());
        }
        match boot(farm, cfg) {
            Ok(s) => return Ok(s),
            Err(e) => {
                eprintln!("botfarm: boot failed: {e}");
                last = e;
            }
        }
    }
    Err(format!("vanilla failed to boot {BOOT_TRIES} times: {last}"))
}

fn tap_full(cfg: &Config, s: &Server) -> bool {
    capture::len(&s.v.live("tap.jsonl")) > cfg.tap_mb * 3 / 4 * (1 << 20)
}

/// Lane `i`: holds its install's lock, boots, and plays scenarios until the farm hands out no
/// more; replays it started finish inside `scope`.
pub fn run<'s, 'e: 's>(farm: &'e Farm<'e>, scope: &'s Scope<'s, 'e>, i: u32) -> Result<(), String> {
    let (dir, slot, _lock) = install::claim(&farm.cfg.server_dir, i, &farm.cfg.stop_file)?;
    let cfg = farm.cfg.lane(slot, dir);
    let mut server = reboot(farm, &cfg)?;
    while let Some(n) = farm.take_scenario() {
        if !server.v.alive() || tap_full(&cfg, &server) {
            let why = if server.v.alive() { "capture near its cap" } else { "died" };
            eprintln!("botfarm: restarting vanilla {} ({why})", server.k);
            server.v.stop();
            server = reboot(farm, &cfg)?;
        }
        let name = &cfg.scenarios[(n as usize - 1) % cfg.scenarios.len()];
        let mut cx = scenario::Ctx {
            farm,
            cfg: &cfg,
            map: server.map.as_deref(),
            rallies: server.rallies.as_deref(),
            boot_s: std::mem::take(&mut server.boot_s),
        };
        let played = scenario::play(&mut cx, &mut server.v, server.k, n, name);
        if played.rec.status == "setup-failed" {
            // Its console (web RCON) broke: every later scenario on it would fail the same way.
            eprintln!("botfarm: restarting vanilla {} (s{n} setup failed)", server.k);
            server.v.stop();
            server = reboot(farm, &cfg)?;
        }
        let slot = farm.replay_slot();
        let map = server.map.clone();
        scope.spawn(move || {
            let r = land::land(farm, map.as_deref(), played);
            drop(slot);
            farm.announce(&r);
        });
    }
    server.v.stop();
    Ok(())
}
