//! `+rsf.trace <toml>`: probes.toml's format armed at every `#[hit]`/`#[port]` fn — the params
//! that convert, `Entity` params as net ids, and the result (`ret` on by default), into
//! `trace.jsonl` beside probe.jsonl. Separate from `+rsf.probes` so regress's probes≠ never sees
//! it. Off, a `#[hit]` call costs one relaxed load of its own static; armed, only the named fns
//! build records. Records wait for the step's end ([`flush`]) to resolve their entities.

use std::io::Write;

use bevy_ecs::prelude::{Entity, Resource, World};
use serde_json::{Map, Value};

use super::{ProbeConfig, Probes, hit};
use crate::config::ServerConfig;

#[derive(Resource, Clone)]
pub struct Trace(pub(super) Probes);

/// A finished record whose `Entity` values still need the world.
pub(super) struct Pending {
    pub rec: Map<String, Value>,
    pub ents: Vec<(String, Entity)>,
}

impl Trace {
    pub fn new(mut cfg: ProbeConfig, epoch0: f64, w: Box<dyn Write + Send>) -> Self {
        cfg.0.values_mut().for_each(|s| s.ret = true);
        Self(Probes::with(cfg, epoch0, w, true))
    }
}

/// Arms the fns `cfg.trace` names and inserts [`Trace`], writing `trace.jsonl`.
pub fn install(world: &mut World, cfg: &ServerConfig) {
    let Some(tc) = cfg.trace.clone() else { return };
    let path = super::out_path(cfg).with_file_name("trace.jsonl");
    let file = match std::fs::File::create(&path) {
        Ok(f) => f,
        Err(e) => {
            tracing::error!("trace off: {}: {e}", path.display());
            return;
        }
    };
    let armed = arm(&tc);
    let missing: Vec<&str> = tc.0.values().map(|s| s.f.as_str()).filter(|f| !armed.contains(f)).collect();
    tracing::info!("trace: {} fns armed → {}; no #[hit]/#[port] fn for: {missing:?}", armed.len(), path.display());
    // `replay calldiff`: a vanilla call of an armed fn ours never made is a missing call, not an unported one
    let fns_path = path.with_file_name("trace.fns.json");
    let inlines: std::collections::BTreeMap<&str, &[&str]> =
        hit::all().filter(|h| !h.inlines.is_empty()).filter_map(|h| Some((tc.0.get(h.tag)?.f.as_str(), h.inlines))).collect();
    if let Err(e) = std::fs::write(&fns_path, serde_json::json!({ "armed": armed, "inlines": inlines }).to_string()) {
        tracing::error!("{}: {e}", fns_path.display());
    }
    let epoch0 = world.resource::<crate::persist::Persist>().epoch0;
    let w = Box::new(std::io::BufWriter::with_capacity(1 << 16, file));
    world.insert_resource(Trace::new(tc, epoch0, w));
}

/// Sets the armed bit of every instrumented fn `cfg` names (by `fn` or a tag); the caller chain
/// on when a spec reads it. Returns the configured fns armed.
pub fn arm(cfg: &ProbeConfig) -> Vec<&str> {
    cfg.chain_on();
    let mut out: Vec<&str> = hit::all()
        .filter_map(|h| {
            let s = cfg.0.get(h.tag)?;
            h.arm();
            Some(s.f.as_str())
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Before a `process::exit` (scenario `rsf.end`): the step's trace records, then both writers'
/// buffers (else probe.jsonl / trace.jsonl end empty).
pub fn finish(world: &World) {
    flush(world);
    if let Some(t) = world.get_resource::<Trace>() {
        t.0.flush();
    }
    if let Some(p) = world.get_resource::<super::Probes>() {
        p.flush();
    }
}

/// Writes the step's trace records, each `Entity` as its net id (a killed one's from [`note_killed`],
/// `"e<id>"` without one); a record without `ent` takes its first `Entity` param's.
pub fn flush(world: &World) {
    let Some(t) = world.get_resource::<Trace>() else { return };
    let mut o = t.0.out();
    let pending = std::mem::take(&mut o.pending);
    let gone = std::mem::take(&mut o.gone);
    for p in pending {
        let resolved = p.ents.into_iter().map(|(n, e)| {
            let id = super::ent(world, e).or_else(|| gone.get(&e).copied());
            (n, id.map_or_else(|| Value::String(format!("e{e}")), Value::from))
        });
        write(&mut o.w, p.rec, resolved);
    }
}

/// `kill`'s note, while a trace is armed, of `e`'s net id before it despawns (read by [`flush`]).
pub fn note_killed(world: &World, e: Entity, id: u64) {
    if let Some(t) = world.get_resource::<Trace>() {
        t.0.out().gone.insert(e, id);
    }
}

fn write(w: &mut dyn Write, mut rec: Map<String, Value>, ents: impl Iterator<Item = (String, Value)>) {
    let mut first = None;
    if let Some(Value::Object(v)) = rec.get_mut("v") {
        for (n, id) in ents {
            if n != "ret" && first.is_none() {
                first = Some(id.clone());
            }
            v.insert(n, id);
        }
    }
    if let Some(id) = first
        && rec.get("ent").is_none_or(Value::is_null)
    {
        rec.insert("ent".into(), id);
    }
    _ = writeln!(w, "{}", Value::Object(rec));
}

/// Unresolved records left at exit (no step ran after them): entities as `"e<id>"`.
pub(super) fn drain(o: &mut super::Out) {
    for p in std::mem::take(&mut o.pending) {
        let ents = p.ents.into_iter().map(|(n, e)| (n, Value::String(format!("e{e}"))));
        write(&mut o.w, p.rec, ents);
    }
}
