//! `task modscan:load`: loads each plugin of a directory (out/modscan/src/oxide, the top 50) into
//! the real host, one process per plugin (a process holds one CoreCLR), and ranks what stopped
//! them: compile errors and the stand-in members that threw. Writes `<out>/load.json` + `load.md`.
//!
//!   plugin-load --host out/plugins/26139947 --plugins out/modscan/src/oxide --out out/modscan [-j N]
//!   plugin-load --one <file.cs|-> --host <dir>   (child: prints one report line)
//!   plugin-load soak --host <dir> --plugins <dir> --load <load.json> --out <dir>   (soak/mod.rs)

mod deps;
mod rank;
mod soak;
mod world;

use deps::requires;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use rsf_plugins::{Caller, PluginHost, SOURCE_CLIENT, Settings};

const CHILD_TIMEOUT: Duration = Duration::from_secs(120);
/// Children at once: 0.5–0.7 GB RSS and ~2 cores each, on a 16-core box shared with other sessions.
const DEFAULT_JOBS: usize = 6;
const REPORT_PREFIX: &str = "RSF-LOAD-REPORT ";
/// Item definitions and the StringPool (run from the repo root, as the task does).
const TRUTH: &str = "out/truth/26139947";

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "soak") {
        return soak::main(&args[1..]);
    }
    let opt =|k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let host = PathBuf::from(opt("--host").ok_or("--host <dir> required")?);
    if let Some(one) = opt("--one") {
        return child(&host, &one);
    }
    let plugins = PathBuf::from(opt("--plugins").ok_or("--plugins <dir> required")?);
    let out = PathBuf::from(opt("--out").ok_or("--out <dir> required")?);
    let only = opt("--only");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&plugins)
        .map_err(|e| format!("{}: {e}", plugins.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "cs"))
        .filter(|p| only.as_deref().is_none_or(|o| p.file_stem().is_some_and(|s| s == o)))
        .collect();
    files.sort();
    let jobs = match opt("-j") {
        Some(j) => j.parse::<usize>().ok().filter(|&j| j > 0).ok_or("-j <N>: N >= 1")?,
        None => DEFAULT_JOBS,
    };
    let started = Instant::now();
    let baseline = run_child(&host, "-")?;
    let runs = load_all(&host, &files, &baseline, jobs);
    eprintln!("{} plugins in {:.0}s (-j {jobs})", runs.len(), started.elapsed().as_secs_f64());
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let order = rank::order(&plugins);
    let (json, md) = rank::write(&runs, &order);
    std::fs::write(out.join("load.json"), json).map_err(|e| e.to_string())?;
    std::fs::write(out.join("load.md"), md).map_err(|e| e.to_string())?;
    let ok = runs.iter().filter(|r| r.loaded()).count();
    eprintln!("{ok}/{} plugins load; wrote {}/load.json and load.md", runs.len(), out.display());
    Ok(())
}

/// One `--one` child per plugin, `jobs` at a time; outcomes in `files` order.
fn load_all(host: &Path, files: &[PathBuf], baseline: &rank::Run, jobs: usize) -> Vec<rank::Outcome> {
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<rank::Outcome>>> = files.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..jobs.min(files.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(f) = files.get(i) else { break };
                    let name = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    let started = Instant::now();
                    let run = run_child(host, &f.to_string_lossy()).unwrap_or_else(rank::Run::crashed);
                    let r = rank::Outcome::of(&name, &run, baseline);
                    eprintln!("{name:<28} {:<9} {:>5.1}s {}", r.status, started.elapsed().as_secs_f64(), r.summary());
                    *slots[i].lock().unwrap_or_else(PoisonError::into_inner) = Some(r);
                }
            });
        }
    });
    slots.into_iter().filter_map(|m| m.into_inner().unwrap_or_else(PoisonError::into_inner)).collect()
}

/// Runs `--one` in a fresh process and parses its report line.
fn run_child(host: &Path, file: &str) -> Result<rank::Run, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(exe)
        .args(["--one", file, "--host"])
        .arg(host)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let deadline = Instant::now() + CHILD_TIMEOUT;
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("timeout".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().find_map(|l| l.strip_prefix(REPORT_PREFIX)).ok_or_else(|| format!("no report ({})", out.status))?;
    rank::Run::parse(line)
}

/// One plugin (or none for `-`): boot, OnServerInitialized, a player joins and chats, a few
/// seconds of frames, then the report.
fn child(host: &Path, file: &str) -> Result<(), String> {
    let root = std::env::temp_dir().join(format!("rsf-plugin-load-{}", std::process::id()));
    std::fs::create_dir_all(root.join("plugins")).map_err(|e| e.to_string())?;
    if file != "-" {
        for dep in std::iter::once(PathBuf::from(file)).chain(deps::with_refs(Path::new(file))) {
            let name = dep.file_name().ok_or("bad file")?;
            std::fs::copy(&dep, root.join("plugins").join(name)).map_err(|e| format!("{}: {e}", dep.display()))?;
        }
    }
    let truth = std::env::var_os("RSF_PLUGIN_TRUTH").map_or_else(|| PathBuf::from(TRUTH), PathBuf::from);
    let truth = std::path::absolute(truth).map_err(|e| e.to_string())?.to_string_lossy().into_owned();
    let mut world = world::Fresh::new(Path::new(&truth));
    // No world: CUI goes through a detached CommunityEntity proxy.
    let info =vec![("rsf.truth".to_owned(), truth), ("rsf.community".to_owned(), "1".to_owned())];
    let s = Settings { root: root.clone(), host_dir: host.into(), server_name: "rsf plugin-load".into(), info };
    let (mut h, _) = PluginHost::start(&s)?;
    let report = rsf_plugins::with_view(&mut world,|| run(&mut h))?;
    println!("{REPORT_PREFIX}{report}");
    // A plugin's Unload may block; the report is out, so do not let that cost the timeout.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(10));
        std::process::exit(0)
    });
    h.shutdown();
    // RSF_PLUGIN_LOAD_KEEP=1: keep Oxide's root (logs/ holds the plugin stack traces).
    if std::env::var_os("RSF_PLUGIN_LOAD_KEEP").is_some() {
        eprintln!("kept {}", root.display());
    } else {
        let _ = std::fs::remove_dir_all(root);
    }
    Ok(())
}

fn run(h: &mut PluginHost) -> Result<String, String> {
    h.server_initialized();
    let who = Caller { user_id: 76561198000000001, user_name: "probe", auth_level: 2, source: SOURCE_CLIENT };
    h.player_connected(&who, "127.0.0.1:50000");
    // Components added on connect Start on the next frame; a real client chats many frames later.
    h.frame(0.0);
    // A real client wakes before it chats (Authentication registers players on wake).
    let me = rsf_plugins::EntityInfo { user_id: who.user_id, ..Default::default() };
    h.entity_hook(rsf_plugins::Hook::OnPlayerSleepEnded, &me, rsf_plugins::Args::default());
    h.chat("hello", &who, 0);
    for i in 0..30 {
        h.frame(f64::from(i) * 0.1);
    }
    Ok(h.report().ok_or("no report")?)
}
