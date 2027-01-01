//! Everything an entry's replay child gets from the regress parent: its image, argv, env and stdio, and
//! the run dir it writes. Not a judge (porttags `judged.rs`): `run.rs` builds no command of its own and
//! hands this only the entry it loaded (porttags `judged_tests.rs`).

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::entry::{self, Entry};
use super::{child, rundir};

/// A capture's own navmesh (vanilla builds it at boot, not bit-identical across boots): the
/// identity's `.navmesh` copied beside the window, which live animals then use.
pub const WINDOW_NAVMESH: &str = "window.navmesh";

/// The `/// port:` tags the replay reached (`rsf_server::probe::write_hits`), kept per entry as
/// `out/regress/<name>/coverage.json` from its newest plain replay (`tools/porttags select`).
pub const COVERAGE: &str = "coverage.json";

/// Built navmesh tiles every det child shares (docs/net/replay/REGRESS.md § Tile cache).
const NAVTILES: &str = "out/navtiles";
/// Another dir for [`NAVTILES`], or `off`.
pub(super) const NAVTILES_ENV: &str = "RSF_REGRESS_NAVTILES";

/// The run dir of `name`'s replay named with `tag` (`rundir.rs`).
pub fn last(name: &str, tag: &str) -> PathBuf {
    entry::store(name).join(rundir::name(tag))
}

/// A window's navmesh: the entry's [`WINDOW_NAVMESH`] else `out/nav/<map>.navmesh` (tools/map-sav.sh).
fn window_navmesh(map: &str, dir: &Path) -> String {
    let own = dir.join(WINDOW_NAVMESH);
    if own.is_file() { own.display().to_string() } else { format!("out/nav/{}.navmesh", map.trim_end_matches(".map")) }
}

/// The server's live animal AI: build 26139947's prefab data, `nav` (none: no navmesh), the install's
/// libRustNative (`RSF_RUSTNATIVE` overrides). The brains' trace goes to `<last>/aitrace.jsonl`
/// (`replay aicmp`).
pub(crate) fn ai_args(nav: Option<&str>, last: &Path) -> String {
    let nav = nav.map_or(String::new(), |n| format!("+rsf.navmesh {n} "));
    let trace = last.join("aitrace.jsonl");
    format!("+rsf.ai data/ai/prefabs-26139947.jsonl {nav}+rsf.navmesh.own 1 +rsf.rustnative {} +rsf.ai.live 1 +rsf.ai.trace {} ", rustnative(), trace.display())
}

/// The libRustNative the live AI loads: `RSF_RUSTNATIVE`, else the install's.
pub(crate) fn rustnative() -> String {
    std::env::var("RSF_RUSTNATIVE").unwrap_or_else(|_| "/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so".into())
}

/// The child replaying `e`'s pinned window into [`last`]`(name, tag)`, `server` (`+k v …`) added, stdout and
/// stderr to `log`.
pub fn command(name: &str, e: &Entry, tag: &str, server: &str, log: File) -> Result<Command, String> {
    let dir = entry::store(name);
    let last = last(name, tag);
    if let Some(spec) = &e.replay.det {
        return det_command(&dir, e, spec, &last, server, log);
    }
    let mut mods: String = e.replay.moderators.iter().map(|id| format!("+moderatorid {id} ")).collect();
    mods.push_str(&format!("+rsf.randlog {} {server} ", last.join("randlog.jsonl").display()));
    // RSF_REGRESS_LIVE_ANIMALS: a trial of the live AI on every entry
    if e.replay.live_animals || std::env::var_os("RSF_REGRESS_LIVE_ANIMALS").is_some() {
        mods.push_str(&ai_args(Some(&window_navmesh(&e.replay.map, &dir)), &last));
    }
    // RSF_REGRESS_FRAME_GRID: a trial of the frame grid on every entry
    if e.replay.frame_grid || std::env::var_os("RSF_REGRESS_FRAME_GRID").is_some() {
        mods.push_str("+rsf.framegrid 1 ");
    }
    // RSF_REGRESS_SERVER: extra server args on every entry (`+rsf.trace F` for a filtered run)
    if let Ok(s) = std::env::var("RSF_REGRESS_SERVER") {
        mods.push_str(&format!("{s} "));
    }
    for a in &e.replay.server {
        mods.push_str(&format!("{a} "));
    }
    let mut cmd = Command::new(child::self_exe()?);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::arg0(&mut cmd, std::env::current_exe().map_err(|err| err.to_string())?);
    cmd.arg(dir.join("tap.jsonl"))
        .args(["--fast", "--session", "all", "--from-mark", &e.replay.from_mark, "--to-mark", &e.replay.to_mark])
        .arg("--save")
        .arg(dir.join(e.replay.save.as_deref().unwrap_or("window.sav")))
        .arg("--map")
        .arg(dir.join(&e.replay.map))
        .args(["--server", &format!("{mods}+rsf.maxconnectionsperip 64")])
        .arg("--out")
        .arg(&last)
        .env("RSF_COVERAGE", last.join(COVERAGE));
    // RSF_REGRESS_COLLIDERS: a trial library for entries on the default one (a bake change's impact),
    // which includes those that pin the installed colliders5.bin by path.
    let trial = std::env::var("RSF_REGRESS_COLLIDERS").ok();
    let pinned = e.replay.colliders.clone().filter(|c| trial.is_none() || !(c.starts_with("out/physics/") && c.ends_with("/colliders5.bin")));
    if let Some(c) = pinned.or(trial) {
        cmd.args(["--colliders", &c]);
    }
    // RSF_REGRESS_TRUTH: a trial truth dump (a staged truth run's impact before installing it)
    if let Ok(t) = std::env::var("RSF_REGRESS_TRUTH") {
        cmd.args(["--truth", &t]);
    }
    if e.replay.console {
        cmd.arg("--console");
    }
    let end = dir.join(e.replay.save_end.as_deref().unwrap_or(crate::statediff::VANILLA_END));
    if end.exists() {
        cmd.arg("--save-end").arg(end);
        if let Some(m) = &e.replay.save_mark {
            cmd.args(["--save-mark", m]);
        }
    }
    with_log(cmd, log)
}

fn with_log(mut cmd: Command, log: File) -> Result<Command, String> {
    let err_log = log.try_clone().map_err(|err| err.to_string())?;
    cmd.stdin(Stdio::null()).stdout(log).stderr(err_log);
    Ok(cmd)
}

/// A det entry's child: `replay det run` on the store (`crate::det`). The recorded bots were vanilla
/// owners (tools/det-record.sh OWNERS), so `moderators` go in as `+ownerid`.
fn det_command(dir: &Path, e: &Entry, spec: &crate::det::Spec, last: &Path, server: &str, log: File) -> Result<Command, String> {
    let mut args: String = e.replay.moderators.iter().map(|id| format!("+ownerid {id} ")).collect();
    args.push_str(server);
    if let Ok(s) = std::env::var("RSF_REGRESS_SERVER") {
        args.push_str(&format!(" {s}"));
    }
    for a in &e.replay.server {
        args.push_str(&format!(" {a}"));
    }
    // a det run takes its truth dir from the server args (det/run.rs config), not --truth
    if let Ok(t) = std::env::var("RSF_REGRESS_TRUTH") {
        args.push_str(&format!(" +rsf.truth {t}"));
    }
    let mut cmd = Command::new(crate::det::physx_exe()?);
    cmd.args(["det", "run"])
        .arg(dir)
        .arg("--out")
        .arg(last)
        .args(["--map", &e.replay.map, "--frames", &spec.frames.to_string(), "--seed", &spec.seed.to_string(), "--dt", &spec.dt.to_string()])
        .args(["--server", args.trim()])
        .env("RSF_COVERAGE", last.join(COVERAGE));
    if spec.no_navmesh() {
        cmd.args(["--navmesh", crate::det::NO_NAVMESH]);
    }
    if let Some(c) = &e.replay.colliders {
        cmd.args(["--colliders", c]);
    }
    let tiles = std::env::var(NAVTILES_ENV).unwrap_or_else(|_| NAVTILES.into());
    if tiles != "off" {
        cmd.args(["--navtiles", &tiles]);
    }
    with_log(cmd, log)
}
