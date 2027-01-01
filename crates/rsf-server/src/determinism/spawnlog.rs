//! Ours' net-id stream (`det-spawns.jsonl` beside `rsf.randlog`), tools/tap SpawnLog's shape:
//! `{"ev":"uid","frame","id","site"}` per [`NetIds::take`](crate::entity::NetIds::take) (site =
//! its caller), `{"ev":"spawn","frame","id","prefab","parent","pos"}` per `Networkable` added,
//! `{"ev":"kill","frame","id","prefab","site"}` per one removed (site = `entity::kill`'s caller),
//! `{"ev":"parent","frame","id","parent"}` per `SetParent` of a spawned one. `frame` is the sim frame (boot = 0);
//! `replay spawndiff` aligns it with vanilla's (docs/net/replay/STREAMS.md § Spawn stream).
//!
//! `take` has no world, so events queue in a static and [`flush`] writes them each step.
//!
//! With [`log_callers`] (`replay det run`) a uid also carries `callers`: the rsf_server fns above
//! `take`, innermost first, from a backtrace, like the tap's `site` chain. rsf-server builds without
//! debug info, so inlined fns are missing and there's no file:line. Off elsewhere: a backtrace per
//! take would slow every regress replay.

use std::io::Write;
use std::panic::Location;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use bevy_ecs::prelude::*;

use crate::entity::{Networkable, Transform};

static ON: AtomicBool = AtomicBool::new(false);
static CALLERS: AtomicBool = AtomicBool::new(false);
static FRAME: AtomicU64 = AtomicU64::new(0);
static LOG: Mutex<Option<Log>> = Mutex::new(None);
/// The running `entity::kill`'s caller: a kill's `site`.
static KILL_SITE: Mutex<Option<&'static Location<'static>>> = Mutex::new(None);

struct Log {
    w: Box<dyn Write + Send>,
    queue: Vec<(u64, Ev)>,
}

enum Ev {
    Uid(u64, &'static Location<'static>, Option<String>),
    Spawn(Entity, u64, u32, Option<[f32; 3]>),
    Kill(u64, u32, Option<&'static Location<'static>>),
    Parent(u64, u64),
}

/// Opens `det-spawns.jsonl` in the randlog's directory when `rsf.randlog` is set.
pub fn install(randlog: Option<&Path>) {
    let Some(path) = randlog.map(|p| p.with_file_name("det-spawns.jsonl")) else { return };
    match std::fs::File::create(&path) {
        Ok(f) => {
            let w = Box::new(std::io::BufWriter::with_capacity(1 << 16, f));
            *lock() = Some(Log { w, queue: Vec::new() });
            ON.store(true, Ordering::Relaxed);
        }
        Err(e) => tracing::error!("spawnlog off: {}: {e}", path.display()),
    }
}

fn lock() -> std::sync::MutexGuard<'static, Option<Log>> {
    LOG.lock().unwrap_or_else(|e| e.into_inner())
}

fn push(ev: Ev) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    if let Some(l) = lock().as_mut() {
        l.queue.push((FRAME.load(Ordering::Relaxed), ev));
    }
}

/// The step's frame, stamped on what's queued until the next.
pub fn set_frame(frame: u64) {
    FRAME.store(frame, Ordering::Relaxed);
}

pub fn log_callers(on: bool) {
    CALLERS.store(on, Ordering::Relaxed);
}

pub fn took(id: u64, at: &'static Location<'static>) {
    let callers = (ON.load(Ordering::Relaxed) && CALLERS.load(Ordering::Relaxed)).then(callers);
    push(Ev::Uid(id, at, callers));
}

const CALLER_DEPTH: usize = 5;

fn callers() -> String {
    let bt = std::backtrace::Backtrace::force_capture().to_string();
    bt.lines()
        .filter_map(|l| l.trim_start().split_once(": ").filter(|(n, _)| n.bytes().all(|b| b.is_ascii_digit())).map(|(_, f)| f))
        .filter_map(|f| f.strip_prefix("rsf_server::"))
        .map(|f| f.rsplit_once("::h").filter(|(_, h)| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit())).map_or(f, |(f, _)| f))
        .filter(|f| !f.contains("{{closure}}") && !f.starts_with("determinism::spawnlog") && !f.starts_with("probe::") && !f.starts_with("entity::NetIds::take"))
        .take(CALLER_DEPTH)
        .collect::<Vec<_>>()
        .join(" < ")
}

pub fn spawned(e: Entity, n: &Networkable) {
    push(Ev::Spawn(e, n.id.0, n.prefab_id, None));
}

/// `e`'s `Spawn` returns here: its queued row keeps this position, where the tap's postfix reads
/// it. For an entity its own frame moves on (a joining player respawns at a second point, a train car takes its track).
pub fn spawn_returned(world: &World, e: Entity) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let Some(at) = position(world, e) else { return };
    let mut guard = lock();
    let rows = guard.as_mut().into_iter().flat_map(|l| l.queue.iter_mut().rev());
    for (_, ev) in rows {
        if let Ev::Spawn(of, _, _, pos) = ev
            && *of == e
        {
            *pos = Some(at);
            return;
        }
    }
}

fn position(world: &World, e: Entity) -> Option<[f32; 3]> {
    world.get::<Transform>(e).map(|t| [t.position.x, t.position.y, t.position.z])
}

pub fn killed(n: &Networkable) {
    let at = *KILL_SITE.lock().unwrap_or_else(|e| e.into_inner());
    push(Ev::Kill(n.id.0, n.prefab_id, at));
}

/// A spawned entity's `SetParent` (tools/tap's postfix): `{"ev":"parent","frame","id","parent"}`.
pub fn parented(world: &World, e: Entity, parent: Option<Entity>) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let id = |e| world.get::<Networkable>(e).map(|n| n.id.0);
    if let Some(child) = id(e) {
        push(Ev::Parent(child, parent.and_then(id).unwrap_or(0)));
    }
}

/// Sets the running kill's caller; the previous one back.
pub fn kill_site(at: Option<&'static Location<'static>>) -> Option<&'static Location<'static>> {
    std::mem::replace(&mut *KILL_SITE.lock().unwrap_or_else(|e| e.into_inner()), at)
}

/// Writes what's queued; a spawn's position (but [`spawn_returned`]'s) and parent are read now (end of its frame).
pub fn flush(world: &World) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let mut guard = lock();
    let Some(l) = guard.as_mut() else { return };
    for (frame, ev) in std::mem::take(&mut l.queue) {
        let rec = match ev {
            Ev::Uid(id, at, None) => serde_json::json!({ "ev": "uid", "frame": frame, "id": id, "site": format!("{}:{}", at.file(), at.line()) }),
            Ev::Uid(id, at, Some(callers)) => {
                serde_json::json!({ "ev": "uid", "frame": frame, "id": id, "site": format!("{}:{}", at.file(), at.line()), "callers": callers })
            }
            Ev::Spawn(e, id, prefab, at) => {
                let pos = at.or_else(|| position(world, e));
                // vanilla's tap logs parentEntity; SpawnedBy is ownership (a loose map marker dies with its machine)
                let parent = crate::parent::of(world, e)
                    .map(|p| p.entity)
                    .or_else(|| crate::children::parent_of(world, e))
                    .and_then(|p| world.get::<Networkable>(p))
                    .map_or(0, |n| n.id.0);
                serde_json::json!({ "ev": "spawn", "frame": frame, "id": id, "prefab": prefab, "parent": parent, "pos": pos })
            }
            Ev::Kill(id, prefab, at) => {
                let site = at.map_or_else(String::new, |a| format!("{}:{}", a.file(), a.line()));
                serde_json::json!({ "ev": "kill", "frame": frame, "id": id, "prefab": prefab, "site": site })
            }
            Ev::Parent(id, parent) => serde_json::json!({ "ev": "parent", "frame": frame, "id": id, "parent": parent }),
        };
        _ = writeln!(l.w, "{rec}");
    }
    _ = l.w.flush();
}
