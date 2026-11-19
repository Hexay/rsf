//! `plugin-load soak` (`task plugins:soak`): rsf-server with every plugin of `--plugins` that
//! loaded clean in `--load`, bots playing on it for `--seconds`, then the plugin errors grouped
//! by cause in `<out>/soak.md` + `soak.json`. See docs/server/PLUGINS-SOAK.md.

mod report;
mod sim_clock;

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;

const MAP: &str = "out/m2-26139947-2000/proceduralmap.2000.2026.289.map";
const SAVE: &str = "out/m2-26139947-2000/proceduralmap.2000.2026.289.sav";
const RALLIES: &str = "out/botfarm/rallies-proceduralmap.2000.2026.289.json";
const SURFACE: &str = "data/surface/26139947/surface.json";
const COVERAGE: &str = "out/botfarm/coverage.json";
/// `LoopbackAuth::BASE_ID`: bot `i`'s SteamID is this + i.
const BOT_ID: u64 = 76_561_190_000_000_000;
const AUTO_BOTS: u64 = 3;
const SCRIPT_BOTS: u64 = 2;
/// The scripted bots' `--id-base`.
const SCRIPT_IDS: u64 = 10;
const BOOT_TIMEOUT: Duration = Duration::from_secs(300);
const STOP_TIMEOUT: Duration = Duration::from_secs(120);

struct Opts {
    host: PathBuf,
    plugins: PathBuf,
    load: PathBuf,
    out: PathBuf,
    server: PathBuf,
    client: PathBuf,
    script: PathBuf,
    seconds: u64,
    /// With it, `seconds` is only the wall cap (`sim_clock`).
    sim_seconds: Option<u64>,
    port: u16,
}

impl Opts {
    fn parse(args: &[String]) -> Result<Opts, String> {
        let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
        let req = |k: &str| opt(k).map(PathBuf::from).ok_or(format!("{k} required"));
        let num = |k: &str, d: u64| opt(k).map_or(Ok(d), |v| v.parse().map_err(|_| format!("{k}: not a number")));
        Ok(Opts {
            host: req("--host")?,
            plugins: req("--plugins")?,
            load: req("--load")?,
            out: req("--out")?,
            server: opt("--server").unwrap_or("target/sim/rsf-server".into()).into(),
            client: opt("--client").unwrap_or("target/sim/rsf-client".into()).into(),
            script: opt("--script").unwrap_or("data/plugins/soak.txt".into()).into(),
            seconds: num("--seconds", 240)?,
            sim_seconds: opt("--sim-seconds").map(|v| v.parse().map_err(|_| "--sim-seconds: not a number")).transpose()?,
            port: num("--port", 29520)? as u16,
        })
    }
}

#[derive(Deserialize)]
struct LoadJson {
    plugins: Vec<LoadState>,
}

#[derive(Deserialize)]
struct LoadState {
    name: String,
    status: String,
}

pub fn main(args: &[String]) -> Result<(), String> {
    let o = Opts::parse(args)?;
    let _ = std::fs::remove_dir_all(&o.out);
    let root = o.out.join("root");
    std::fs::create_dir_all(root.join("plugins")).map_err(|e| e.to_string())?;
    let names = stage(&o, &root.join("plugins"))?;
    eprintln!("soak: {} plugins, {} s of bots (sim cap {:?} s)", names.len(), o.seconds, o.sim_seconds);
    let log = o.out.join("server.log");
    let (mut server, mut console) = start_server(&o, &root, &log)?;
    let booted = wait_boot(&root, &log, names.len(), &mut server);
    let bots = match booted {
        Ok(()) => {
            for id in bot_ids() {
                let _ = writeln!(console, "oxide.grant user {id} *");
            }
            play(&o)
        }
        Err(e) => vec![format!("boot: {e}")],
    };
    let stopped = stop(&mut server);
    drop(console);
    let r = report::Report::collect(&root, &log);
    let header = format!(
        "# Plugin soak (`task plugins:soak`)\n\n{} plugins ({}), {} s of bots: {}. Server stop: {stopped}.",
        names.len(),
        names.join(", "),
        o.seconds,
        bots.join("; ")
    );
    let json = serde_json::json!({"plugins": names, "seconds": o.seconds, "sim_seconds": o.sim_seconds, "bots": bots, "stop": stopped, "report": r});
    std::fs::write(o.out.join("soak.json"), serde_json::to_string_pretty(&json).unwrap_or_default()).map_err(|e| e.to_string())?;
    std::fs::write(o.out.join("soak.md"), report::markdown(&r, &header)).map_err(|e| e.to_string())?;
    let totals: Vec<String> = r.totals.iter().map(|(k, n)| format!("{k} {n}")).collect();
    eprintln!("soak: {} errors in {} groups ({}); {} stand-in members hit; {}", r.errors(), r.groups.len(), totals.join(", "), r.hits.len(), stopped);
    for g in r.groups.iter().take(15) {
        let k = &g.key;
        eprintln!("{:>5} {:<7} {:<22} {:<24} {}", g.count, k.kind, k.plugin, k.site, k.error.chars().take(90).collect::<String>());
    }
    eprintln!("wrote {}/soak.md and soak.json", o.out.display());
    Ok(())
}

fn bot_ids() -> impl Iterator<Item = u64> {
    (0..AUTO_BOTS).chain(SCRIPT_IDS..SCRIPT_IDS + SCRIPT_BOTS).map(|i| BOT_ID + i)
}

/// Copies the clean-loading plugins (and what they require) into `dir`; their names.
fn stage(o: &Opts, dir: &Path) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(&o.load).map_err(|e| format!("{}: {e}", o.load.display()))?;
    let load: LoadJson = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", o.load.display()))?;
    let mut names = Vec::new();
    for s in load.plugins.iter().filter(|s| s.status == "ok") {
        let file = o.plugins.join(format!("{}.cs", s.name));
        if !file.is_file() {
            continue;
        }
        for f in std::iter::once(file.clone()).chain(super::requires(&file)) {
            let name = f.file_name().ok_or("bad file")?;
            std::fs::copy(&f, dir.join(name)).map_err(|e| format!("{}: {e}", f.display()))?;
        }
        names.push(s.name.clone());
    }
    Ok(names)
}

fn start_server(o: &Opts, root: &Path, log: &Path) -> Result<(Child, ChildStdin), String> {
    let out = File::create(log).map_err(|e| e.to_string())?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut args: Vec<String> = ["+rsf.map", MAP, "+rsf.save", SAVE, "+server.ip", "127.0.0.1", "+rsf.auth", "dev", "+rsf.cfgdir", "none"]
        .map(String::from)
        .into();
    args.extend(["+server.port".into(), o.port.to_string()]);
    args.extend(["+rsf.plugins".into(), root.to_string_lossy().into_owned()]);
    args.extend(["+rsf.pluginhost".into(), o.host.to_string_lossy().into_owned()]);
    if let Some(t) = std::env::var_os("RSF_PLUGIN_TRUTH") {
        args.extend(["+rsf.truth".into(), t.to_string_lossy().into_owned()]);
    }
    for id in bot_ids() {
        args.extend(["+moderatorid".into(), id.to_string()]);
    }
    // e.g. "+rsf.lockstep 0.03125": scene spawn groups (NPCs) only run under lockstep
    if let Some(extra) = std::env::var_os("RSF_SOAK_SERVER_ARGS") {
        args.extend(extra.to_string_lossy().split_whitespace().map(String::from));
    }
    let mut child = Command::new(&o.server)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("{}: {e}", o.server.display()))?;
    let stdin = child.stdin.take().ok_or("no stdin")?;
    Ok((child, stdin))
}

/// Listening, then every staged plugin loaded (or the boot's load wait over), then a settle.
fn wait_boot(root: &Path, log: &Path, plugins: usize, server: &mut Child) -> Result<(), String> {
    let deadline = Instant::now() + BOOT_TIMEOUT;
    let mut listening = None;
    while Instant::now() < deadline {
        if let Ok(Some(st)) = server.try_wait() {
            return Err(format!("server exited ({st})"));
        }
        let text = std::fs::read_to_string(log).unwrap_or_default();
        if let Some(line) = text.lines().find(|l| l.contains("running without plugins")) {
            return Err(line.rsplit_once("plugins: ").map_or(line, |(_, r)| r).to_owned());
        }
        if listening.is_none() && text.contains("listening on") {
            listening = Some(Instant::now());
        }
        if let Some(t) = listening
            && (loaded(root) >= plugins || t.elapsed() > Duration::from_secs(150))
        {
            std::thread::sleep(Duration::from_secs(10));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err("boot timeout".into())
}

fn loaded(root: &Path) -> usize {
    std::fs::read_dir(root.join("logs"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("oxide_"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default().matches("[Info] Loaded plugin ").count())
        .sum()
}

/// The auto bots for the whole run, beside scripted passes back to back; one summary per process.
fn play(o: &Opts) -> Vec<String> {
    let start = Instant::now();
    let total = Duration::from_secs(o.seconds);
    let auto = bot(o, "auto", &["--bots", &AUTO_BOTS.to_string(), "--scenario", "auto"], o.seconds).map(|c| (c, "auto".to_owned()));
    let mut out = Vec::new();
    let mut pass = 0;
    while start.elapsed() + Duration::from_secs(20) < total && !sim_clock::reached(o.sim_seconds) {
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
        Ok((c, name)) => out.insert(0, finish(o, c, &name, o.seconds)),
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

/// Ctrl+C (the server's shutdown: OnServerShutdown, the report, every plugin's Unload).
fn stop(server: &mut Child) -> String {
    #[cfg(unix)]
    // SAFETY: plain kill(2) on our own child's pid.
    unsafe {
        libc::kill(server.id() as i32, libc::SIGINT)
    };
    let deadline = Instant::now() + STOP_TIMEOUT;
    while Instant::now() < deadline {
        if let Ok(Some(s)) = server.try_wait() {
            return format!("exited ({s})");
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = server.kill();
    let _ = server.wait();
    "killed after the stop timeout".into()
}
