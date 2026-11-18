//! Function probes (`+rsf.probes <toml>`): one record per call of a configured `/// port:`
//! function into `probe.jsonl` — beside `rsf.capture` when set, else the cwd. Spec, config and
//! record format: docs/net/PROBES.md. Three ways in: `#[port]` on the function (rsf-port; records
//! what converts generically, `scope.rs`), `probe::call` with a hand-built [`Site`] (ent, user,
//! watch paths), or rsf-io's `traced` (`io_sink.rs`). Off (no `Probes` resource), a call site costs one resource lookup or one
//! thread-local read; on, one hash lookup per unconfigured function.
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
mod hit;
mod scope;
pub mod io_sink;
mod value;

use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bevy_ecs::prelude::{Entity, Resource, World};
use serde::Deserialize;
use serde_json::{Map, Value};

pub use arg::{Arg, ProbeArg, RecArg, SkipArg};
pub use hit::{Hit, HitRef, hits, write_hits};
pub use inventory;
pub use rsf_port::{hit, port};
pub use scope::{Port, Scope, enter, exit, scope};
pub use value::{V, bits};

use crate::config::ServerConfig;
use crate::entity::player::Player;
use crate::sim::SimTime;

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
        let mut m = HashMap::new();
        for s in &f.probe {
            s.tags.iter().for_each(|t| _ = m.insert(t.clone(), s.clone()));
        }
        f.probe.into_iter().for_each(|s| _ = m.insert(s.f.clone(), s));
        Ok(Self(m))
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
}

struct Out {
    seq: u64,
    depth: u32,
    w: Box<dyn Write + Send>,
}

impl Probes {
    pub fn new(cfg: ProbeConfig, epoch0: f64, w: Box<dyn Write + Send>) -> Self {
        Self(Arc::new(Inner { fns: cfg.0, epoch0, out: Mutex::new(Out { seq: 0, depth: 0, w }) }))
    }

    fn out(&self) -> std::sync::MutexGuard<'_, Out> {
        self.0.out.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn flush(&self) {
        _ = self.out().w.flush();
    }

    /// The record time of a call now: the sim's epoch plus sim time.
    fn t(&self, world: &World) -> f64 {
        self.0.epoch0 + world.resource::<SimTime>().now.as_secs_f64()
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
    let Some(pc) = cfg.probes.clone() else { return };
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

/// A probed call in progress; its record is written when it drops (`ret` adds the result).
pub struct Call {
    p: Probes,
    ret: bool,
    head: Map<String, Value>,
    v: Map<String, Value>,
}

/// Starts a record of `f` when it is configured; `site` runs only then.
pub fn call(world: &World, f: &'static str, site: impl FnOnce(&World) -> Site) -> Option<Call> {
    let probes = world.get_resource::<Probes>()?;
    let spec = probes.0.fns.get(f)?;
    Some(start(probes, spec, probes.t(world), site(world), false))
}

/// `loose`: the site could not tell `ent`/`user` (docs/net/PROBES.md § Comparing).
fn start(p: &Probes, spec: &Spec, t: f64, s: Site, loose: bool) -> Call {
    let (seq, depth) = {
        let mut o = p.out();
        o.seq += 1;
        o.depth += 1;
        (o.seq - 1, o.depth - 1)
    };
    let mut head = Map::new();
    head.insert("t".into(), t.into());
    head.insert("seq".into(), seq.into());
    head.insert("fn".into(), spec.f.clone().into());
    head.insert("depth".into(), depth.into());
    head.insert("ent".into(), s.ent.into());
    head.insert("user".into(), s.user.into());
    if loose {
        head.insert("loose".into(), true.into());
    }
    let v = select(spec, s.v);
    Call { p: p.clone(), ret: spec.ret, head, v }
}

/// The fields `spec` asks for, from what the site provides; asked-for and not provided → null,
/// as vanilla records a missing parameter.
fn select(spec: &Spec, given: Vec<(&'static str, V)>) -> Map<String, Value> {
    let get = |k: &str| given.iter().find(|(n, _)| *n == k).map_or(Value::Null, |(_, v)| v.json());
    let mut v = Map::new();
    match &spec.args {
        Some(args) => args.iter().for_each(|a| _ = v.insert(a.clone(), get(a))),
        None => given.iter().filter(|(n, _)| !n.contains('.')).for_each(|(n, x)| _ = v.insert((*n).into(), x.json())),
    }
    for w in &spec.watch {
        v.insert(w.clone(), get(w));
    }
    v
}

impl Call {
    fn ret_value(&mut self, r: V) {
        if self.ret {
            self.v.insert("ret".into(), r.json());
        }
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        let mut rec = std::mem::take(&mut self.head);
        rec.insert("v".into(), Value::Object(std::mem::take(&mut self.v)));
        let mut o = self.p.out();
        o.depth = o.depth.saturating_sub(1);
        let line = Value::Object(rec).to_string();
        _ = writeln!(o.w, "{line}");
    }
}

/// `r`, recorded as `call`'s result.
pub fn ret<T: Clone + Into<V>>(call: Option<Call>, r: T) -> T {
    if let Some(mut c) = call {
        c.ret_value(r.clone().into());
    }
    r
}

/// The SteamID of `e` when it is a player.
pub fn user(world: &World, e: Entity) -> Option<u64> {
    world.get::<Player>(e).map(|p| p.userid)
}

/// The net id of `e`.
pub fn ent(world: &World, e: Entity) -> Option<u64> {
    world.get::<crate::entity::Networkable>(e).map(|n| n.id.0)
}

#[cfg(test)]
mod tests;
