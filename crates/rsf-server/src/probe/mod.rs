//! Function probes (`+rsf.probes <toml>`): one record per call of a configured `/// port:`
//! function into `probe.jsonl` — beside `rsf.capture` when set, else the cwd. Spec, config and
//! record format: docs/net/PROBES.md. Three ways in: `#[port]` on the function (rsf-port; records
//! what converts generically, `scope.rs`), `probe::call` with a hand-built [`Site`] (ent, user,
//! watch paths), or rsf-io's `traced` (`io_sink.rs`). Off (no `Probes` resource), a call site costs one resource lookup or one
//! thread-local read; on, one hash lookup per unconfigured function. `when` filters (`when.rs`),
//! `stack` caller chains (`frames.rs`); `+rsf.trace` arms `#[hit]` fns apart (`trace.rs`).
//!
//! ```ignore
//! let p = probe::call(world, "Planner.HasLineOfSight", |w| Site {
//!     ent: None,
//!     user: probe::user(w, player),
//!     v: vec![("deployPos", deploy.into()), ("player.eyes.position", eyes.into())],
//! });
//! probe::ret(p, ok)
//! ```

mod arg;
mod frames;
mod hit;
mod host;
mod record;
mod scope;
pub mod io_sink;
pub mod trace;
mod value;
mod when;

use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use bevy_ecs::prelude::{Entity, Resource, World};
use serde::Deserialize;
use serde_json::Value;

pub use arg::{Arg, EntOf, ProbeArg, ProbeEnt, RecArg, RecEnt, SkipArg, SkipEnt};
pub use hit::{Hit, HitRef, hits, write_hits};
pub use host::{HostOf, HostScope, ProbeHost, RecHost, SkipHost, host, host_scope};
pub use inventory;
pub use rsf_port::{hit, port};
pub use frames::Frame;
pub use record::{Call, call, prefab, ret};
use record::start;
pub use scope::{Port, Scope, enter, exit, open, scope};
pub use value::{V, bits};
pub use when::{At, When};

use crate::config::ServerConfig;
use crate::entity::player::Player;

/// One `[[probe]]` table of data/probes.toml.
#[derive(Debug, Clone, Deserialize)]
pub struct Spec {
    #[serde(rename = "fn")]
    pub f: String,
    /// `None`: every simple-typed parameter the call site provides (names without a `.`).
    pub args: Option<Vec<String>>,
    #[serde(default)]
    pub watch: Vec<String>,
    #[serde(default)]
    pub ret: bool,
    /// `/// port:` tags that name this fn other than `fn` itself; a call site may use either.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Generated (data/probes.auto.toml): recorded by `#[port]` functions only.
    #[serde(default)]
    pub auto: bool,
    pub when: Option<When>,
    /// Records `stack`: the innermost `#[hit]`/`#[port]` fns in flight (`frames.rs`).
    #[serde(default)]
    pub stack: usize,
    /// Records only while a call of this fn (a `#[hit]`/`#[port]` tag) is in flight.
    pub within: Option<String>,
    /// Expanded offline (`botfarm probes-expand`); left in a config, an error.
    #[serde(default)]
    callees: usize,
    #[serde(default)]
    callers: usize,
}

/// Specs by `fn` and by each of their `tags`.
#[derive(Debug, Clone, Default)]
pub struct ProbeConfig(pub HashMap<String, Spec>);

impl ProbeConfig {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            probe: Vec<Spec>,
        }
        let f: File = toml::from_str(text).map_err(|e| e.to_string())?;
        if let Some(s) = f.probe.iter().find(|s| s.callees + s.callers > 0) {
            return Err(format!("{}: callees/callers: expand first (botfarm probes-expand)", s.f));
        }
        let mut m = HashMap::new();
        for s in &f.probe {
            s.tags.iter().for_each(|t| _ = m.insert(t.clone(), s.clone()));
        }
        f.probe.into_iter().for_each(|s| _ = m.insert(s.f.clone(), s));
        Ok(Self(m))
    }

    /// Turns the caller chain on when a spec reads it (`stack`, `within`).
    pub fn chain_on(&self) {
        if self.0.values().any(|s| s.stack > 0 || s.within.is_some()) {
            frames::on();
        }
    }

    /// The configured fns a `#[port]` function or rsf-io's `traced` records when reached. (A
    /// hand-written `probe::call` site is not registered: the replay counts the fns ours recorded too.)
    pub fn instrumented(&self) -> Vec<String> {
        self.fns_of(scope::ports().chain(rsf_io::trace::names()))
    }

    fn fns_of<'a>(&self, tags: impl Iterator<Item = &'a str>) -> Vec<String> {
        let out: BTreeSet<&str> = tags.filter_map(|t| self.0.get(t)).map(|s| s.f.as_str()).collect();
        out.into_iter().map(str::to_owned).collect()
    }

    /// probe.fns.json: `fns` (instrumented), `config` (every configured fn), `hit_only` (configured
    /// fns ours ports with only `#[hit]`: reached but never recorded).
    pub fn fns_json(&self) -> Value {
        let fns = self.instrumented();
        let config = self.fns_of(self.0.values().map(|s| s.f.as_str()));
        let hit_only: Vec<String> = self.fns_of(hit::hits().0.into_iter()).into_iter().filter(|f| !fns.contains(f)).collect();
        serde_json::json!({ "fns": fns, "config": config, "hit_only": hit_only })
    }
}

/// What a call site knows of the call: `this`'s net id, the player's SteamID, the values by name
/// (parameters, and watch paths read before the call).
#[derive(Default)]
pub struct Site {
    pub ent: Option<u64>,
    pub user: Option<u64>,
    pub v: Vec<(&'static str, V)>,
}

#[derive(Resource, Clone)]
pub struct Probes(Arc<Inner>);

struct Inner {
    fns: HashMap<String, Spec>,
    epoch0: f64,
    out: Mutex<Out>,
    /// The `when.prefab` filters have their ids (the string pool was there).
    resolved: OnceLock<()>,
    /// `+rsf.trace`'s: records wait in `Out::pending` for `trace::flush`.
    trace: bool,
}

struct Out {
    seq: u64,
    depth: u32,
    w: Box<dyn Write + Send>,
    pending: Vec<trace::Pending>,
}

impl Drop for Out {
    fn drop(&mut self) {
        trace::drain(self);
    }
}

impl Probes {
    pub fn new(cfg: ProbeConfig, epoch0: f64, w: Box<dyn Write + Send>) -> Self {
        Self::with(cfg, epoch0, w, false)
    }

    fn with(cfg: ProbeConfig, epoch0: f64, w: Box<dyn Write + Send>, trace: bool) -> Self {
        let out = Mutex::new(Out { seq: 0, depth: 0, w, pending: Vec::new() });
        Self(Arc::new(Inner { fns: cfg.0, epoch0, out, resolved: OnceLock::new(), trace }))
    }

    fn resolve(&self, world: &World) {
        if self.0.resolved.get().is_some() || !world.contains_resource::<crate::truth::StringPool>() {
            return;
        }
        self.0.fns.values().filter_map(|s| s.when.as_ref()).for_each(|w| w.resolve(world));
        _ = self.0.resolved.set(());
    }

    fn out(&self) -> std::sync::MutexGuard<'_, Out> {
        self.0.out.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn flush(&self) {
        _ = self.out().w.flush();
    }
}

/// Writes the probe and trace records out before a `process::exit` (it runs no destructors).
pub fn flush_all(world: &World) {
    trace::flush(world);
    if let Some(p) = world.get_resource::<Probes>() {
        p.flush();
    }
    if let Some(t) = world.get_resource::<trace::Trace>() {
        t.0.flush();
    }
}

/// Where ours writes `probe.jsonl`.
pub fn out_path(cfg: &ServerConfig) -> PathBuf {
    let dir = cfg.capture.as_deref().and_then(Path::parent).unwrap_or(Path::new(""));
    dir.join("probe.jsonl")
}

/// Inserts [`Probes`] when `cfg` names a config, and writes `probe.fns.json` beside the records
/// ([`ProbeConfig::fns_json`]). Needs `Persist` (the epoch).
pub fn install(world: &mut World, cfg: &ServerConfig) {
    trace::install(world, cfg);
    let Some(pc) = cfg.probes.clone() else { return };
    pc.chain_on();
    let path = out_path(cfg);
    let fns = pc.fns_json();
    let file = match std::fs::File::create(&path).and_then(|f| {
        std::fs::write(path.with_file_name("probe.fns.json"), fns.to_string())?;
        Ok(f)
    }) {
        Ok(f) => f,
        Err(e) => {
            tracing::error!("probes off: {}: {e}", path.display());
            return;
        }
    };
    tracing::info!("probes: {} functions → {}", fns["fns"].as_array().map_or(0, Vec::len), path.display());
    let epoch0 = world.resource::<crate::persist::Persist>().epoch0;
    let w = Box::new(std::io::BufWriter::with_capacity(1 << 16, file));
    world.insert_resource(Probes::new(pc, epoch0, w));
}

/// The SteamID of `e` when it is a player.
pub fn user(world: &World, e: Entity) -> Option<u64> {
    world.get::<Player>(e).map(|p| p.userid)
}

/// The net id of `e`.
pub fn ent(world: &World, e: Entity) -> Option<u64> {
    world.get::<crate::entity::Networkable>(e).map(|n| n.id.0)
}
