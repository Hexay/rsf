//! Entities a call can meet that its walk recorded no node for, as the run's clients last saw them: the tap.jsonl beside
//! the probe.jsonl. Written to [`Vector::around`].

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::path::Path;

use base64::Engine as _;
use serde_json::{Map, Value};

use crate::client_info::bytes;
use crate::format::{Node, Vector};
use crate::proto::{DEFAULT_SCHEMA, ENTITY, Leaves, Schema, Val};
use crate::save::decode;

const GROUP: &str = "baseNetworkable.group";

#[derive(Clone)]
struct Saved {
    save: String,
    group: Option<u64>,
    block: bool,
    /// An EntityFlags since.
    flags: Option<i32>,
    /// An EntityDestroy since: killed, or out of the clients' sight.
    gone: bool,
}

pub struct Around {
    schema: Schema,
    /// By net id, in the tap's order.
    seen: BTreeMap<u64, Vec<(f64, Saved)>>,
}

impl Around {
    /// None: the run has no tap.jsonl.
    pub fn load(tap: &Path) -> Result<Option<Self>, String> {
        let Ok(file) = std::fs::File::open(tap) else { return Ok(None) };
        let mut around = Self { schema: Schema::load(Path::new(DEFAULT_SCHEMA))?, seen: BTreeMap::new() };
        for line in BufReader::new(file).lines() {
            let line = line.map_err(|e| format!("{}: {e}", tap.display()))?;
            if !["Entities", "EntityFlags", "EntityDestroy"].iter().any(|t| line.contains(t)) {
                continue;
            }
            // a capture's last line may be cut off
            let Ok(rec) = serde_json::from_str::<Value>(&line) else { continue };
            around.take(&rec).map_err(|e| format!("{}: {e}", tap.display()))?;
        }
        Ok(Some(around))
    }

    fn take(&mut self, rec: &Value) -> Result<(), String> {
        let text = |k: &str| rec.get(k).and_then(Value::as_str);
        let (Some("out"), Some(ty), Some(t), Some(raw)) = (text("dir"), text("type"), rec.get("t").and_then(Value::as_f64), text("raw")) else { return Ok(()) };
        let raw = bytes(raw)?;
        if rec.get("len").and_then(Value::as_u64) != u64::try_from(raw.len()).ok() {
            return Err(format!("{ty} at {t}: raw cut short"));
        }
        if ty == "Entities" {
            // message id, the entity's number, the record
            let save = raw.get(5..).ok_or("Entities: too short")?;
            let leaves = self.schema.leaves(ENTITY, save)?;
            let id = number(&leaves, "baseNetworkable.uid").ok_or("Entities: no net id")?;
            let block = leaves.keys().any(|k| k == "buildingBlock" || k.starts_with("buildingBlock."));
            let save = base64::engine::general_purpose::STANDARD.encode(save);
            self.seen.entry(id).or_default().push((t, Saved { save, group: number(&leaves, GROUP), block, flags: None, gone: false }));
            return Ok(());
        }
        // message id, net id
        let id = raw.get(1..9).and_then(|b| b.try_into().ok()).map(u64::from_le_bytes).ok_or_else(|| format!("{ty}: too short"))?;
        let Some(list) = self.seen.get_mut(&id) else { return Ok(()) };
        let Some((_, mut s)) = list.last().cloned() else { return Ok(()) };
        match ty {
            "EntityDestroy" => s.gone = true,
            "EntityFlags" => s.flags = Some(raw.get(9..13).and_then(|b| b.try_into().ok()).map(i32::from_le_bytes).ok_or("EntityFlags: too short")?),
            _ => return Ok(()),
        }
        list.push((t, s));
        Ok(())
    }

    /// Gives `v`, called at `t`, the held entities its nodes' items name and the building blocks in its nodes' network groups.
    pub fn fill(&self, v: &mut Vector, t: f64) -> Result<(), String> {
        let (mut held, mut groups) = (BTreeSet::new(), BTreeSet::new());
        for save in v.pre.nodes.iter().filter_map(|n| n.save.as_deref()) {
            let leaves = decode(&self.schema, save)?;
            held.extend(leaves.iter().filter(|(k, _)| k.ends_with(".heldEntity")).filter_map(|(_, v)| id_of(v)));
            groups.extend(number(&leaves, GROUP));
        }
        let at = |list: &[(f64, Saved)]| list.iter().rfind(|(at, _)| *at <= t).map(|(_, s)| s.clone());
        let live = self.seen.iter().filter(|(id, _)| v.pre.node(**id).is_none()).filter_map(|(id, list)| Some((*id, at(list)?)));
        v.around = live
            .filter_map(|(id, s)| {
                // an item names its held entity while that lives, whoever sees it
                let ty = match (held.contains(&id), s.block && !s.gone && s.group.is_some_and(|g| groups.contains(&g))) {
                    (true, _) => "HeldEntity",
                    (_, true) => "BuildingBlock",
                    _ => return None,
                };
                let flags: Map<String, Value> = s.flags.map(|f| ("flags".to_owned(), f.into())).into_iter().collect();
                Some(Node { id: Some(id), ty: ty.to_owned(), v: flags, inv: None, save: Some(s.save), save_rt: None, info: None, destroyed: false, host: None, at: None })
            })
            .collect();
        Ok(())
    }
}

fn number(leaves: &Leaves, key: &str) -> Option<u64> {
    leaves.get(key).and_then(id_of)
}

fn id_of(v: &Val) -> Option<u64> {
    match v {
        Val::U(n) | Val::Id(_, n) => Some(*n),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_around_until_destroyed_and_a_held_entity_while_an_item_names_it() -> Result<(), String> {
        let schema = Schema::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(DEFAULT_SCHEMA))?;
        let mut a = Around { schema, seen: BTreeMap::new() };
        let mut send = |t: f64, ty: &str, raw: &str| a.take(&serde_json::json!({"t": t, "dir": "out", "type": ty, "len": raw.len() / 2, "raw": raw}));
        // baseNetworkable { uid 7, group 5, prefabID 1 }, an empty buildingBlock (twig); { uid 8, group 9, prefabID 1 }
        send(1.0, "Entities", "91010000000a060807100518013200")?;
        send(1.0, "Entities", "91020000000a06080810091801")?;
        send(2.0, "EntityFlags", "a3080000000000000000040000")?;
        send(3.0, "EntityDestroy", "92070000000000000000")?;
        send(3.0, "EntityDestroy", "92080000000000000000")?;
        // baseNetworkable { uid 9, group 5 }, storageBox.contents.contents[0].heldEntity 8
        let save = base64::engine::general_purpose::STANDARD.encode(bytes("0a04080910057a070a05a206025008")?);
        let node = serde_json::json!({"id": 9, "type": "StorageContainer", "v": {}, "save": save});
        let v = serde_json::json!({"fn": "T.M", "ent": 9, "args": {}, "pre": {"nodes": [node]}, "post": {}, "calls": [], "src": "t#1"});
        let mut v: Vector = serde_json::from_value(v).map_err(|e| e.to_string())?;
        let mut at = |t: f64| a.fill(&mut v, t).map(|()| v.around.iter().map(|n| (n.id, n.v.get("flags").and_then(Value::as_i64))).collect::<Vec<_>>());
        assert_eq!(at(0.5)?, []);
        assert_eq!(at(1.5)?, [(Some(7), None), (Some(8), None)]);
        assert_eq!(at(3.5)?, [(Some(8), Some(1024))]);
        Ok(())
    }
}
