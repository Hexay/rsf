//! What a run's clients set in `Connection.info`, from the tap.jsonl beside its probe.jsonl: a probe's snapshot has the
//! player's save, which holds nothing of its connection. Written to a player node's [`Node::info`].

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

use crate::format::{Node, Vector};
use crate::proto::{DEFAULT_SCHEMA, Schema, Val};
use crate::save::decode;

pub type Info = BTreeMap<String, String>;

/// From `t` on the connection of `user` (SteamID) has `info`; None: it is gone, or changed in a way not read here.
struct Change {
    t: f64,
    user: u64,
    info: Option<Info>,
}

pub struct ClientInfo {
    schema: Schema,
    changes: Vec<Change>,
}

impl ClientInfo {
    /// None: the run has no tap.jsonl.
    pub fn load(tap: &Path) -> Result<Option<Self>, String> {
        let Ok(file) = std::fs::File::open(tap) else { return Ok(None) };
        let schema = Schema::load(Path::new(DEFAULT_SCHEMA))?;
        let (mut users, mut changes) = (HashMap::new(), Vec::new());
        for line in BufReader::new(file).lines() {
            let line = line.map_err(|e| format!("{}: {e}", tap.display()))?;
            if !["GiveUserInformation", "Ready", "DisconnectReason", "ConsoleCommand"].iter().any(|t| line.contains(t)) {
                continue;
            }
            // a capture's last line may be cut off
            let Ok(rec) = serde_json::from_str::<Value>(&line) else { continue };
            changes.extend(change(&schema, &mut users, &rec).map_err(|e| format!("{}: {e}", tap.display()))?);
        }
        Ok(Some(Self { schema, changes }))
    }

    /// Gives `v`'s player nodes the info their connections had at `t`.
    pub fn fill(&self, v: &mut Vector, t: f64) -> Result<(), String> {
        for n in &mut v.pre.nodes {
            if let Some(user) = self.user(n)? {
                n.info = self.changes.iter().rfind(|c| c.user == user && c.t <= t).and_then(|c| c.info.clone());
            }
        }
        Ok(())
    }

    fn user(&self, n: &Node) -> Result<Option<u64>, String> {
        let Some(save) = n.save.as_deref() else { return Ok(None) };
        Ok(match decode(&self.schema, save)?.get("basePlayer.userid") {
            Some(Val::U(id)) => Some(*id),
            _ => None,
        })
    }
}

/// `users`: transport connection → SteamID, known from its GiveUserInformation on.
fn change(schema: &Schema, users: &mut HashMap<u64, u64>, rec: &Value) -> Result<Option<Change>, String> {
    let text = |k: &str| rec.get(k).and_then(Value::as_str);
    let (Some(t), Some(conn)) = (rec.get("t").and_then(Value::as_f64), rec.get("conn").and_then(Value::as_u64)) else { return Ok(None) };
    let raw = text("raw").map(bytes).transpose()?.unwrap_or_default();
    if (text("dir"), text("type")) == (Some("in"), Some("GiveUserInformation")) {
        // message id, a version byte, userid
        let id = raw.get(2..10).and_then(|b| b.try_into().ok()).ok_or("GiveUserInformation: too short")?;
        users.insert(conn, u64::from_le_bytes(id));
        return Ok(None);
    }
    let Some(&user) = users.get(&conn) else { return Ok(None) };
    let info = match (text("dir"), text("type")) {
        (Some("in"), Some("Ready")) => Some(ready(schema, raw.get(1..).unwrap_or_default())?),
        (Some("in"), Some("DisconnectReason")) => None,
        // BasePlayer.SetInfo, ServerSetGod
        (Some("in"), Some("ConsoleCommand")) if [&b"setinfo"[..], b"god"].iter().any(|c| raw.windows(c.len()).any(|w| w == *c)) => None,
        _ => return Ok(None),
    };
    Ok(Some(Change { t, user, info }))
}

/// ClientReady's `clientInfo`, which ServerMgr sets on the connection.
fn ready(schema: &Schema, msg: &[u8]) -> Result<Info, String> {
    let leaves = schema.leaves("ProtoBuf.ClientReady", msg)?;
    let pairs = (0..).map_while(|i| {
        let text = |f: &str| match leaves.get(&format!("clientInfo[{i}].{f}")) {
            Some(Val::Str(s)) => Some(s.clone()),
            _ => None,
        };
        Some((text("name")?, text("value")?))
    });
    Ok(pairs.collect())
}

pub(crate) fn bytes(hex: &str) -> Result<Vec<u8>, String> {
    (0..hex.len()).step_by(2).map(|i| hex.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok()).ok_or("raw: not hex".to_owned())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ready_sets_the_info_until_the_client_leaves() -> Result<(), String> {
        let schema = Schema::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(DEFAULT_SCHEMA))?;
        // bot 0's own, repro gun-mods
        let raw = "900a9d808080000a0f636c69656e742e686561646c657373120a7273662d636c69656e740a92808080000a0a676c6f62616c2e676f64120454727565";
        let mut users = HashMap::new();
        let mut of = |ty: &str, raw: &str| change(&schema, &mut users, &serde_json::json!({"t": 1.5, "conn": 7, "dir": "in", "type": ty, "raw": raw}));
        assert!(of("Ready", raw)?.is_none());
        assert!(of("GiveUserInformation", "9ee400fc8725ffff0f01")?.is_none());
        let c = of("Ready", raw)?.ok_or("no change")?;
        assert_eq!((c.t, c.user), (1.5, 76_561_190_000_000_000));
        assert_eq!(c.info.ok_or("no info")?["global.god"], "True");
        assert!(of("DisconnectReason", "")?.is_some_and(|c| c.info.is_none()));
        assert!(of("Tick", "")?.is_none());
        Ok(())
    }
}
