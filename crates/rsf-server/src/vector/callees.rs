//! The port's direct probed callees (`Observed.calls`): every fn a vector names or records as a
//! callee is armed as `+rsf.trace` arms it, and the call runs under a [`Trace`] writing to memory.
//! Depth 0 is the vector's fn; depth 1 records, in exit order, are its direct callees (vanilla's
//! `calls`, rsf-vectors `extract`).

use std::collections::HashSet;
use std::io::Write;
use std::sync::{Arc, Mutex};

use bevy_ecs::prelude::World;
use rsf_vectors::format::Call;
use serde_json::Value;

use crate::probe::trace::{self, Trace};
use crate::probe::ProbeConfig;

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl Write for Buf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(b);
        Ok(b.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub struct Tracer(Buf);

/// Arms `probed` and inserts the in-memory [`Trace`].
pub fn install(world: &mut World, probed: &HashSet<String>) -> Result<Tracer, String> {
    let toml: String = probed.iter().map(|f| format!("[[probe]]\nfn = {}\n", Value::from(f.as_str()))).collect();
    let cfg = ProbeConfig::parse(&toml)?;
    trace::arm(&cfg);
    let buf = Buf::default();
    world.insert_resource(Trace::new(cfg, 0.0, Box::new(buf.clone())));
    Ok(Tracer(buf))
}

impl Tracer {
    /// Ends the trace: the direct callees, entities as net ids.
    pub fn calls(self, world: &mut World) -> Vec<Call> {
        trace::flush(world);
        world.remove_resource::<Trace>();
        let text = std::mem::take(&mut *self.0.0.lock().unwrap_or_else(|e| e.into_inner()));
        String::from_utf8_lossy(&text)
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|r| r.get("depth").and_then(Value::as_u64) == Some(1))
            .map(|r| {
                let mut args = r.get("v").and_then(Value::as_object).cloned().unwrap_or_default();
                let ret = args.remove("ret");
                let f = r.get("fn").and_then(Value::as_str).unwrap_or("").to_owned();
                Call { f, ent: r.get("ent").and_then(Value::as_u64), args, ret, ..Call::default() }
            })
            .collect()
    }
}
