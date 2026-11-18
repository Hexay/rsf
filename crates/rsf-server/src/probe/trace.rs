//! `+rsf.trace <toml>`: probes.toml's format armed at every `#[hit]`/`#[port]` fn — the params
//! that convert and the result, into `trace.jsonl` beside probe.jsonl. Separate from
//! `+rsf.probes` so regress's probes≠ never sees it. Off, a `#[hit]` call costs one relaxed load
//! of its own static; armed, only the named fns build records.

use bevy_ecs::prelude::{Resource, World};

use super::{ProbeConfig, Probes, hit};
use crate::config::ServerConfig;

#[derive(Resource, Clone)]
pub struct Trace(pub(super) Probes);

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
    let epoch0 = world.resource::<crate::persist::Persist>().epoch0;
    let w = Box::new(std::io::BufWriter::with_capacity(1 << 16, file));
    world.insert_resource(Trace(Probes::new(tc, epoch0, w)));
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
