//! `replay det run`: ours booted from the det run's boot save in lockstep (`+rsf.lockstep`, the
//! seed, the recorded input and scenario), stepped through vanilla's frames 0..=N, saved, judged.

use std::path::{Path, PathBuf};

use rsf_server::ServerConfig;
use rsf_server::determinism::{input, lockstep_defaults, start};
use rsf_server::sim::SimTime;

use super::{OURS_END, Spec, WORLD, boot, judge, sends};
use crate::regress::{flag, parse_flags};

pub fn run(args: &[String]) -> Result<(), String> {
    let (pos, flags) = parse_flags(args, &[])?;
    let [store] = pos.as_slice() else { return Err("usage: replay det run <store> --out DIR --map F --frames N …".into()) };
    let store = Path::new(store);
    let need = |k: &str| flag(&flags, k).ok_or(format!("--{k} required"));
    let out = PathBuf::from(need("out")?);
    let num = |k: &str, d: f64| flag(&flags, k).map_or(Ok(d), |v| v.parse::<f64>().map_err(|e| format!("--{k} {v}: {e}")));
    let navmesh = flag(&flags, "navmesh").map(str::to_owned);
    let spec = Spec { frames: num("frames", f64::NAN)? as u32, seed: num("seed", 1.0)? as i32, dt: num("dt", 0.03125)?, navmesh };
    if spec.frames == 0 {
        return Err("--frames N required".into());
    }
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    // gotcha: a rerun's boot would load the last run's end save (persist::startup_save prefers rsf.persist)
    match std::fs::remove_file(out.join(OURS_END)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", out.join(OURS_END).display())),
        _ => {}
    }
    if let Some(d) = flag(&flags, "navtiles") {
        rsf_nav::build::cache::enable(Path::new(d)).map_err(|e| format!("--navtiles {d}: {e}"))?;
    }
    let pins = boot::pins(store, &out)?;
    let server = format!("+rsf.pins {} {}", pins.display(), flag(&flags, "server").unwrap_or(""));
    let cfg = config(store, &out, &spec, need("map")?, flag(&flags, "colliders"), &server)?;
    drive(cfg, &spec, &out)?;
    let [read, built, failed] = rsf_nav::build::cache::counts();
    println!("det: navmesh tiles: {read} read, {built} built, {failed} failed");
    judge::write(store, &out, &spec)
}

/// `replay det judge <store> --out DIR --frames N`: judges a finished run dir again, rewriting its report.json and report.txt.
pub fn judge_again(args: &[String]) -> Result<(), String> {
    let (pos, flags) = parse_flags(args, &[])?;
    let [store] = pos.as_slice() else { return Err("usage: replay det judge <store> --out DIR --frames N".into()) };
    let out = flag(&flags, "out").ok_or("--out required")?;
    let frames = flag(&flags, "frames").ok_or("--frames required")?.parse::<u32>().map_err(|e| format!("--frames: {e}"))?;
    let spec = Spec { frames, seed: 1, dt: 0.03125, navmesh: None };
    judge::write(Path::new(store), Path::new(out), &spec)
}

fn config(store: &Path, out: &Path, spec: &Spec, map: &str, colliders: Option<&str>, server: &str) -> Result<ServerConfig, String> {
    let p = |f: &Path| f.display().to_string();
    let mut a: Vec<String> = [
        ("+rsf.map", p(&store.join(map))),
        ("+rsf.save", p(&store.join(WORLD))),
        ("+rsf.truth", rsf_server::config::DEFAULT_TRUTH.to_owned()),
        ("+server.ip", "127.0.0.1".into()),
        ("+server.port", "0".into()),
        ("+rsf.query", "false".into()),
        ("+rsf.cfgdir", "none".into()),
        ("+rsf.physx", "1".into()),
        ("+rsf.physx.rides", "0".into()),
        ("+rsf.physx.thrown", "0".into()),
        ("+rsf.lockstep", spec.dt.to_string()),
        ("+rsf.detseed", spec.seed.to_string()),
        ("+rsf.randlog", p(&out.join("randlog.jsonl"))),
        ("+rsf.persist", p(&out.join(OURS_END))),
        ("+rsf.detinvokes", p(&out.join(super::starts::OURS))),
    ]
    .into_iter()
    .flat_map(|(k, v)| [k.to_owned(), v])
    .collect();
    for (k, f) in [("+rsf.scenario", "scenario.txt"), ("+rsf.detinput", "det-input.bin")] {
        if store.join(f).is_file() {
            a.extend([k.to_owned(), p(&store.join(f))]);
        }
    }
    if store.join(super::PROBES).is_file() {
        // the capture path only anchors trace.jsonl in the run dir (probe::out_path); lockstep captures nothing
        a.extend(["+rsf.trace".to_owned(), p(&store.join(super::PROBES)), "+rsf.capture".to_owned(), p(&out.join("capture.jsonl"))]);
    }
    if let Some(c) = colliders {
        a.extend(["+rsf.colliders".to_owned(), c.to_owned()]);
    }
    // vanilla's det run thinks every brain; no pins drive a det run's animals or NPCs
    let mesh = store.join(crate::regress::spawn::WINDOW_NAVMESH);
    let nav = if spec.no_navmesh() {
        None
    } else if mesh.is_file() {
        Some(mesh.display().to_string())
    } else {
        return Err(format!("{} missing: copy the boot save's <sav>.navmesh there (regress pin-det does)", mesh.display()));
    };
    let ai = crate::regress::spawn::ai_args(nav.as_deref(), out) + "+rsf.npc.live 1";
    a.extend(ai.split_whitespace().map(str::to_owned));
    a.extend(server.split_whitespace().map(str::to_owned));
    ServerConfig::from_args(a)
}

/// runtime.rs's lockstep boot and sim loop, unpaced: boot is ours' frame 0, step k is vanilla's
/// frame k-1, so N+1 steps end where DetMode's boundary end save is taken (RSF_DET_ENDSAVE=boundary).
fn drive(mut cfg: ServerConfig, spec: &Spec, out: &Path) -> Result<(), String> {
    let lockstep = lockstep_defaults(&mut cfg).ok_or("lockstep off")?;
    let determ = cfg.determ.clone();
    rsf_server::determinism::spawnlog::log_callers(true);
    let mut ls = crate::fast::Lockstep::boot(cfg)?;
    let w = ls.sim.world_mut();
    w.insert_resource(lockstep);
    start::install(w, spec.dt, &determ);
    rsf_server::rand::log::flush(w);
    let randlog = out.join("randlog.jsonl");
    let boot = boot::report(&randlog, boot::count_lines(&randlog))?;
    std::fs::write(out.join(boot::REPORT), boot.to_string()).map_err(|e| e.to_string())?;
    let mut sends = sends::Writer::create(&out.join(sends::OURS))?;
    for f in 0..=i64::from(spec.frames) {
        let w = ls.sim.world_mut();
        let now = w.resource::<SimTime>().now + lockstep.0;
        let events = input::due(w);
        let cmds = ls.sim.step(now, events);
        sends.step(f, &cmds)?;
    }
    sends.finish()?;
    let w = ls.sim.world_mut();
    // DetMode's boundary save runs before frame N+1's update, on that frame's clocks (`cachedTime`):
    // `now` already is (a step ahead of `Time.time`), the frame-derived clocks need its frame
    // TODO(exact): `Time.fixedTime` there is frame N's last fixed step; `persist::clocks::fixed_time` floors N+1's time
    w.resource_mut::<SimTime>().frame += 1;
    let saved = rsf_server::persist::save_now(w);
    rsf_server::rand::log::flush(w);
    rsf_server::probe::trace::finish(w);
    if saved { Ok(()) } else { Err("ours' end save failed".into()) }
}
