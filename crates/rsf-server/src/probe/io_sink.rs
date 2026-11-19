//! rsf-io's `traced` calls as probe records: the graph's ports are not `#[port]` fns.

use bevy_ecs::prelude::World;
use rsf_io::graph::Io;
use std::collections::BTreeSet;
use std::sync::Mutex;

use serde_json::{Map, Value};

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

    fn wants_this(&self, f: &str) -> bool {
        !scope::this_watches(f).is_empty()
    }

    fn enter_this(&mut self, f: &str, ent: Option<u64>, args: &[(&'static str, Value)], this: Option<&Map<String, Value>>) {
        let watches = scope::this_watches(f);
        self.0.push(scope::enter(f, false, |s| {
            s.ent = ent;
            s.v = args.iter().map(|(k, v)| (*k, V::Json(v.clone()))).collect();
            for w in &watches {
                let v = w.strip_prefix("this.").and_then(|k| this?.get(k)).cloned().unwrap_or(Value::Null);
                s.v.push((intern(w), V::Json(v)));
            }
        }));
    }

    fn exit(&mut self, ret: Option<Value>) {
        if let Some(c) = self.0.pop() {
            scope::exit(c, || ret.map(V::Json));
        }
    }
}

/// A watch path as the `&'static` name `Site` keys take: one leak per distinct configured path.
fn intern(w: &str) -> &'static str {
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut names = NAMES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(n) = names.get(w) {
        return n;
    }
    let n: &'static str = Box::leak(w.to_owned().into_boxed_str());
    names.insert(n);
    n
}

/// Gives `io` a sink while `world` records probes.
pub fn attach(world: &World, io: &mut Io) {
    if io.probe.is_none() && world.contains_resource::<Probes>() {
        io.probe = Some(Box::new(IoSink::default()));
    }
}
