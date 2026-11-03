//! `<out>/idmap.json` for the end-of-window world-state diff: vanilla id → ours for every entity
//! (`net`) and item/container (`uid`) the replay paired. See docs/net/REPLAY.md § World-state diff.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Item as ProtoItem, ItemContainer as ProtoContainer};
use serde_json::json;

#[derive(Debug, Default)]
pub struct IdPairs {
    pub net: BTreeMap<u64, u64>,
    pub uid: BTreeMap<u64, u64>,
}

/// Every entity, container and item uid a save holds: ours loads them under the same ids.
pub fn loaded_ids(entities: &[ProtoEntity]) -> HashSet<u64> {
    fn container(out: &mut HashSet<u64>, c: &ProtoContainer) {
        out.insert(c.uid.0);
        for i in &c.contents {
            item(out, i);
        }
    }
    fn item(out: &mut HashSet<u64>, i: &ProtoItem) {
        out.insert(i.uid.0);
        if let Some(c) = i.contents.as_deref() {
            container(out, c);
        }
    }
    let mut out = HashSet::new();
    for e in entities {
        out.extend(e.base_networkable.as_ref().map(|n| n.uid.0));
        for c in rsf_server::persist::load::containers(e) {
            container(&mut out, c);
        }
        if let Some(i) = e.world_item.as_ref().and_then(|w| w.item.as_deref()) {
            item(&mut out, i);
        }
    }
    out
}

/// The members' pairs merged (the first member to pair an id wins), minus identity pairs of ids
/// the window's save held, written to `path`. Returns `(net, uid, conflicts)` counts.
pub fn write(path: &Path, members: &[IdPairs], loaded: &HashSet<u64>) -> Result<(usize, usize, usize), String> {
    let mut merged = IdPairs::default();
    let mut conflicts = 0;
    for m in members {
        for (side, out) in [(&m.net, &mut merged.net), (&m.uid, &mut merged.uid)] {
            for (&v, &o) in side.iter().filter(|&(v, o)| v != o || !loaded.contains(v)) {
                conflicts += usize::from(*out.entry(v).or_insert(o) != o);
            }
        }
    }
    let keyed = |m: &BTreeMap<u64, u64>| m.iter().map(|(v, o)| (v.to_string(), *o)).collect::<BTreeMap<_, _>>();
    let doc = json!({ "identity_for_loaded": true, "net": keyed(&merged.net), "uid": keyed(&merged.uid) });
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    crate::write(path, &text)?;
    Ok((merged.net.len(), merged.uid.len(), conflicts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_pairs_of_loaded_ids_are_left_out_and_the_first_member_wins() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("replay-idmap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("idmap.json");
        let a = IdPairs { net: [(5, 5), (900, 901)].into(), uid: [(7, 7), (950, 950)].into() };
        let b = IdPairs { net: [(900, 902)].into(), uid: BTreeMap::new() };
        let loaded: HashSet<u64> = [5, 7].into();
        assert_eq!(write(&path, &[a, b], &loaded)?, (1, 1, 1));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        assert_eq!(v, json!({ "identity_for_loaded": true, "net": { "900": 901 }, "uid": { "950": 950 } }));
        _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
