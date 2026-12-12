//! The shadow's trace: one JSON line per state entry, vanilla's (`"src":"van"`, from the window's
//! `herd_state`s) and ours' (`"ours"`), plus each leaf or body ours reached without a port
//! (`"unported"`). Written outside the run dir (`rsf.livestock.shadow <dir>`: `<dir>/<entry>.jsonl`).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use super::records::Records;

pub struct Trace(Option<BufWriter<File>>);

impl Trace {
    /// No `dir`: nothing is traced.
    pub fn open(dir: Option<&Path>, entry: &str) -> Self {
        let Some(dir) = dir else { return Self(None) };
        let path = dir.join(format!("{entry}.jsonl"));
        let f = std::fs::create_dir_all(dir).and_then(|_| File::create(&path));
        match f {
            Ok(f) => {
                tracing::info!("rsf.livestock.shadow: tracing to {}", path.display());
                Self(Some(BufWriter::new(f)))
            }
            Err(e) => {
                tracing::warn!("rsf.livestock.shadow {}: {e}", path.display());
                Self(None)
            }
        }
    }

    fn line(&mut self, v: serde_json::Value) {
        if let Some(w) = &mut self.0 {
            let _ = writeln!(w, "{v}");
        }
    }

    pub fn vanilla(&mut self, r: &Records) {
        let mut ids: Vec<_> = r.entries.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            for e in &r.entries[&id] {
                self.line(serde_json::json!({"src": "van", "ent": id, "tt": e.tt, "state": e.state}));
            }
        }
    }

    pub fn ours(&mut self, id: u64, state: &str, tt: f64) {
        self.line(serde_json::json!({"src": "ours", "ent": id, "tt": tt as f32, "state": state}));
    }

    pub fn unported(&mut self, id: u64, what: &str, tt: f64) {
        self.line(serde_json::json!({"src": "unported", "ent": id, "tt": tt as f32, "what": what}));
    }

    pub fn arrived(&mut self, id: u64, pos: [f32; 3], tt: f64) {
        self.line(serde_json::json!({"src": "arrived", "ent": id, "tt": tt as f32, "pos": pos}));
    }

    /// The agent after a tick that moved it (`ls.h.agent_tick`).
    pub fn pose(&mut self, id: u64, g: &rsf_ai::agent::Agent, dt: f32, tt: f64) {
        self.line(serde_json::json!({"src": "pose", "ent": id, "tt": tt as f32, "dt": dt, "pos": g.position, "rot": g.rotation,
            "speed": g.speed, "desired": g.desired, "vel": g.velocity, "next": g.next}));
    }

    pub fn target(&mut self, id: u64, target: Option<u64>, tt: f64) {
        self.line(serde_json::json!({"src": "target", "ent": id, "tt": tt as f32, "target": target}));
    }

    pub fn hit(&mut self, id: u64, attacker: u64, tt: f64) {
        self.line(serde_json::json!({"src": "hit", "ent": id, "tt": tt as f32, "attacker": attacker}));
    }

    pub fn flush(&mut self) {
        if let Some(w) = &mut self.0 {
            let _ = w.flush();
        }
    }
}
