//! A case: the concrete op list one Sim ran, replayable without the generator. Ops whose bytes
//! depend on server state at that moment (`Join`'s wake tick, `Probe`) are built at run time.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// Transport connect only (no handshake).
    Connect { conn: u64 },
    /// Connect → GiveUserInformation → Ready → loading → a JUMP tick that wakes the sleeper.
    Join { conn: u64, userid: u64 },
    Send {
        conn: u64,
        hex: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
    /// The same packet `n` times in one step.
    Flood { conn: u64, hex: String, n: u32, #[serde(default)] note: String },
    /// A valid tick at the server's own idea of the player: a kick here is a failure.
    Probe { conn: u64 },
    /// Kills (or wounds) the connection's player server-side.
    Kill { conn: u64, wounded: bool },
    Advance { ms: u64 },
    Disconnect { conn: u64 },
    /// `server.save` to bytes, read back, and a fresh Sim restored from it. Last in a case: the
    /// restored Sim resets the shared physics world's dynamic colliders.
    SaveLoad,
}

impl Op {
    pub fn send(conn: u64, data: &[u8], note: impl Into<String>) -> Self {
        Op::Send { conn, hex: hex(data), note: note.into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Case {
    pub seed: u64,
    /// `real` or `synthetic`.
    pub world: String,
    /// `+rsf.moderators` of the run.
    pub moderators: Vec<u64>,
    pub ops: Vec<Op>,
}

impl Case {
    pub fn load(p: &Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        serde_json::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))
    }

    pub fn save(&self, p: &Path) -> Result<(), String> {
        let s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(p, s).map_err(|e| format!("{}: {e}", p.display()))
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex(s: &str) -> Result<Vec<u8>, String> {
    if !s.len().is_multiple_of(2) {
        return Err(format!("odd hex length {}", s.len()));
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}
