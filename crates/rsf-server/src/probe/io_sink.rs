//! rsf-io's `traced` calls as probe records: the graph's ports are not `#[port]` fns.

use bevy_ecs::prelude::World;
use rsf_io::graph::Io;
use serde_json::Value;

use super::{Call, Probes, V, scope};

/// Open records, innermost last (`None`: a call that did not start one).
#[derive(Default)]
pub struct IoSink(Vec<Option<Call>>);

impl std::fmt::Debug for IoSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "IoSink({} open)", self.0.len())
    }
}

impl rsf_io::trace::Sink for IoSink {
    fn wants(&self, f: &str) -> bool {
        scope::configured(f)
    }

    fn enter(&mut self, f: &str, ent: Option<u64>, args: &[(&'static str, Value)]) {
        self.0.push(scope::enter(f, false, |s| {
            s.ent = ent;
            s.v = args.iter().map(|(k, v)| (*k, V::Json(v.clone()))).collect();
        }));
    }

    fn exit(&mut self, ret: Option<Value>) {
        if let Some(c) = self.0.pop() {
            scope::exit(c, || ret.map(V::Json));
        }
    }
}

/// Gives `io` a sink while `world` records probes.
pub fn attach(world: &World, io: &mut Io) {
    if io.probe.is_none() && world.contains_resource::<Probes>() {
        io.probe = Some(Box::new(IoSink::default()));
    }
}
