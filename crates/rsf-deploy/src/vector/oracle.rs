//! The harness's [`Env`]: engine leaves and callees answered from the vector's recorded direct
//! callees, in call order. A leaf it lacks (nested deeper than the checked fn's callees) panics
//! with [`UNRECORDED`]: the vector is skipped, not failed.

use std::collections::{HashMap, HashSet};

use rsf_vectors::{Trace, Vector};
use serde_json::Value;

use crate::env::Env;

pub const UNRECORDED: &str = "leaf not recorded: ";

pub struct Oracle<'a> {
    v: &'a Vector,
    used: HashMap<String, usize>,
    pub trace: Trace,
    /// `_serverSyncVarQueue` bits the port queued.
    pub queued: u32,
}

impl<'a> Oracle<'a> {
    pub fn new(v: &'a Vector, probed: &HashSet<String>) -> Self {
        Self { v, used: HashMap::new(), trace: Trace::new(probed), queued: 0 }
    }

    fn leaf_bool(&mut self, f: &str) -> bool {
        match self.answer(f).and_then(|v| v.as_bool()) {
            Some(b) => b,
            None => std::panic::panic_any(format!("{UNRECORDED}{f}")),
        }
    }
}

impl Env for Oracle<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        self.leaf_bool("BasePlayer.CanBuild")
    }

    fn is_building_authed(&mut self, _player: u64) -> bool {
        self.leaf_bool("BasePlayer.IsBuildingAuthed")
    }

    fn id_in_use(&mut self, _id: &str) -> bool {
        self.leaf_bool("RemoteControlEntity.IDInUse")
    }

    fn queue_sync_var(&mut self, id: u8) {
        if id < 32 {
            self.queued |= 1 << id;
        }
    }

    fn trace(&mut self) -> Option<&mut Trace> {
        Some(&mut self.trace)
    }

    fn answer(&mut self, f: &str) -> Option<Value> {
        let n = self.used.entry(f.to_string()).or_default();
        let hit = self.v.calls.iter().filter(|c| c.f == f).nth(*n)?.ret.clone();
        *n += 1;
        hit
    }
}
