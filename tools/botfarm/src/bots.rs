//! One scenario's bots: `rsf-client bot` (the engine, coverage-steered by coverage.json), or with
//! `--stub` plain `rsf-client join … --cmd` clients that type uncovered user console commands.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::proc::{self, Outcome};

/// Vanilla's RakNet answers ID_IP_RECENTLY_CONNECTED to a second loopback connect sooner.
const JOIN_GAP: Duration = Duration::from_secs(2);
/// Commands a stub must not type: they end the life, leave the server or call out.
const DENY: [&str; 6] = [
    "global.kill",
    "global.respawn",
    "debug.starttutorial",
    "debug.quittutorial",
    "app.pair",
    "app.regeneratetoken",
];

pub struct Plan<'a> {
    pub scenario: &'a str,
    pub seed: u64,
    pub dir: &'a Path,
    pub coverage: &'a Path,
    pub map: Option<&'a Path>,
    /// `rsf-client rallies` output for the map: the groups' build-OK spots.
    pub rallies: Option<&'a Path>,
    /// Uncovered user console commands with their argument types (stub only).
    pub gaps: Vec<(String, Vec<String>)>,
    /// `rsf-client bot --script`: the bots run these steps instead of the scenario loop.
    pub script: Option<&'a Path>,
    /// Group 0's rally (`--rally x,z`), instead of the one picked from `rallies`.
    pub rally: Option<(f32, f32)>,
}

/// A command line for a gap: placeholder values per argument type; `None` if one can't be made.
fn command(name: &str, args: &[String]) -> Option<String> {
    if DENY.contains(&name) {
        return None;
    }
    let mut out = name.to_owned();
    for a in args {
        out.push(' ');
        out.push_str(match a.as_str() {
            "string" => "botfarm",
            "int" | "uint" | "float" => "0",
            "bool" => "false",
            _ => return None,
        });
    }
    Some(out)
}

/// Runs the bots; the outcome is the worst one (a hang over a crash over an exit).
pub fn run(cfg: &Config, p: &Plan) -> Outcome {
    let dir = p.dir.join("bots");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return Outcome::Failed(e.to_string());
    }
    let server = format!("127.0.0.1:{}", cfg.port);
    let total = u64::from(cfg.bots * cfg.groups);
    let deadline = Instant::now() + Duration::from_secs(u64::from(cfg.duration) + 3 * total + 120);
    if !cfg.stub {
        let mut cmd = Command::new(cfg.exe("rsf-client"));
        cmd.args([
            "bot",
            "--server",
            &server,
            "--bots",
            &cfg.bots.to_string(),
            "--groups",
            &cfg.groups.to_string(),
            "--scenario",
            p.scenario,
        ])
        .args([
            "--seed",
            &p.seed.to_string(),
            "--auth",
            "loopback",
            "--duration",
            &cfg.duration.to_string(),
        ])
        .arg("--surface")
        .arg(&cfg.surface)
        .arg("--coverage")
        .arg(p.coverage)
        .arg("--out")
        .arg(&dir);
        // Without the server's .map the bots can't follow the terrain or find dry ground.
        if let Some(m) = p.map {
            cmd.arg("--map").arg(m);
        }
        if let Some(r) = p.rallies {
            cmd.arg("--rallies").arg(r);
        }
        if let Some(s) = p.script {
            cmd.arg("--script").arg(s);
        }
        if let Some((x, z)) = p.rally {
            cmd.arg("--rally").arg(format!("{x},{z}"));
        }
        return match proc::spawn_logged(&mut cmd, &dir.join("bot.log")) {
            Ok(mut c) => proc::wait_until(&mut c, deadline),
            Err(e) => Outcome::Failed(e),
        };
    }
    let cmds: Vec<String> = p.gaps.iter().filter_map(|(n, a)| command(n, a)).collect();
    let mut children = Vec::new();
    for (i, id) in cfg.ids().into_iter().enumerate() {
        if i > 0 {
            std::thread::sleep(JOIN_GAP);
        }
        let mut cmd = Command::new(cfg.exe("rsf-client"));
        cmd.args([
            "join",
            &server,
            "--auth",
            "dev",
            "--userid",
            &id.to_string(),
            "--name",
            &format!("bot{i}"),
        ])
        // No --items: it needs the default loadout, and a bot rejoining its sleeper has another.
        .args(["--walk", "6", "--idle", &(cfg.duration / 2).to_string()]);
        if !cmds.is_empty() {
            for k in 0..3 {
                cmd.args(["--cmd", &cmds[(p.seed as usize + i * 3 + k) % cmds.len()]]);
            }
        }
        match proc::spawn_logged(&mut cmd, &dir.join(format!("bot{i}.log"))) {
            Ok(c) => children.push(c),
            Err(e) => return Outcome::Failed(e),
        }
    }
    let mut worst = Outcome::Exited(0);
    for mut c in children {
        let o = proc::wait_until(&mut c, deadline);
        worst = match (&worst, &o) {
            (Outcome::Hung, _) => Outcome::Hung,
            (_, Outcome::Hung | Outcome::Failed(_)) => o,
            (Outcome::Exited(0), Outcome::Exited(_)) => o,
            _ => worst,
        };
    }
    worst
}
