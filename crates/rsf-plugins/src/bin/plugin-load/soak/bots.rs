//! The soak's bots: 3 auto bots for the whole run beside back-to-back scripted passes, or with
//! `--once` one scripted pass, after which the auto bots are interrupted (they print their summary).

use std::fs::File;
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use super::{MAP, Opts, sim_clock};

const RALLIES: &str = "out/botfarm/rallies-proceduralmap.2000.2026.289.json";
const SURFACE: &str = "data/surface/26139947/surface.json";
const COVERAGE: &str = "out/botfarm/coverage.json";
/// `LoopbackAuth::BASE_ID`: bot `i`'s SteamID is this + i.
const BOT_ID: u64 = 76_561_190_000_000_000;
const AUTO_BOTS: u64 = 3;
const SCRIPT_BOTS: u64 = 2;
/// The scripted bots' `--id-base`.
const SCRIPT_IDS: u64 = 10;

pub fn ids() -> impl Iterator<Item = u64> {
    (0..AUTO_BOTS).chain(SCRIPT_IDS..SCRIPT_IDS + SCRIPT_BOTS).map(|i| BOT_ID + i)
}

/// Runs the bots; one summary per process.
pub fn play(o: &Opts) -> Vec<String> {
    let start = Instant::now();
    let total = Duration::from_secs(o.seconds);
    let auto = bot(o, "auto", &["--bots", &AUTO_BOTS.to_string(), "--scenario", "auto"], o.seconds);
    let mut out = Vec::new();
    let mut pass = 0;
    while start.elapsed() + Duration::from_secs(20) < total && !sim_clock::reached(o.sim_seconds) && !(o.once && pass == 1) {
        pass += 1;
        let left = (total - start.elapsed()).as_secs();
        let name = format!("script-{pass}");
        let script = o.script.to_string_lossy().into_owned();
        let args = ["--bots", &SCRIPT_BOTS.to_string(), "--id-base", &SCRIPT_IDS.to_string(), "--script", &script];
        match bot(o, &name, &args, left) {
            Ok(c) => out.push(finish(o, c, &name, left)),
            Err(e) => {
                out.push(format!("{name}: {e}"));
                break;
            }
        }
    }
    match auto {
        Ok(c) => {
            if o.once {
                interrupt(&c);
            }
            out.insert(0, finish(o, c, "auto", o.seconds));
        }
        Err(e) => out.insert(0, format!("auto: {e}")),
    }
    out
}

fn bot(o: &Opts, name: &str, extra: &[&str], seconds: u64) -> Result<Child, String> {
    let dir = o.out.join(format!("bots-{name}"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let log = File::create(o.out.join(format!("bots-{name}.log"))).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(&o.client);
    cmd.args(["bot", "--server", &format!("127.0.0.1:{}", o.port), "--auth", "dev", "--seed", "1"])
        .args(["--duration", &seconds.to_string(), "--surface", SURFACE, "--map", MAP, "--rallies", RALLIES])
        .arg("--out")
        .arg(&dir)
        .args(extra);
    if Path::new(COVERAGE).is_file() {
        cmd.args(["--coverage", COVERAGE]);
    }
    cmd.stdout(log.try_clone().map_err(|e| e.to_string())?).stderr(log);
    cmd.spawn().map_err(|e| format!("{}: {e}", o.client.display()))
}

/// Waits for a bot process (killed past its duration + 2 min); its outcome histogram line.
fn finish(o: &Opts, mut c: Child, name: &str, seconds: u64) -> String {
    let deadline = Instant::now() + Duration::from_secs(seconds + 120);
    let status = loop {
        match c.try_wait() {
            Ok(Some(s)) => break s.to_string(),
            Ok(None) if sim_clock::reached(o.sim_seconds) => {
                let _ = c.kill();
                let _ = c.wait();
                break "stopped at --sim-seconds".into();
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(500)),
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                break "killed (hung)".into();
            }
        }
    };
    let log = std::fs::read_to_string(o.out.join(format!("bots-{name}.log"))).unwrap_or_default();
    let outcome = log.lines().rev().find_map(|l| l.trim().strip_prefix("by outcome: ")).unwrap_or("no summary");
    format!("{name} {status} ({outcome})")
}

/// SIGINT to our own child (rsf-server shuts down, rsf-client bot prints its summary and exits).
pub fn interrupt(c: &Child) {
    #[cfg(unix)]
    // SAFETY: plain kill(2) on our own child's pid.
    unsafe {
        libc::kill(c.id() as i32, libc::SIGINT)
    };
}
