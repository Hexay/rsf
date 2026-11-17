//! The tagged entities' `PackedSyncVar` sends, ours (`sync_vars::SentLog`) against the vanilla
//! run's tap.jsonl beside its server.log: per entity, the (mask, values) sequence.

use std::collections::BTreeMap;
use std::path::Path;

type Sends = BTreeMap<u64, Vec<(u32, Vec<u8>)>>;

fn unhex(s: &str) -> Option<Vec<u8>> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// tap.jsonl's outbound PackedSyncVar messages: id byte, entity u64, mask u32, values.
fn vanilla(dir: &Path) -> Option<Sends> {
    let text = std::fs::read_to_string(dir.join("tap.jsonl")).ok()?;
    let mut out = Sends::new();
    for v in text.lines().filter(|l| l.contains("\"PackedSyncVar\"")).filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()) {
        let Some(raw) = v.get("raw").and_then(|r| r.as_str()).and_then(unhex).filter(|r| r.len() >= 13) else { continue };
        let ent = u64::from_le_bytes(raw[1..9].try_into().unwrap());
        let mask = u32::from_le_bytes(raw[9..13].try_into().unwrap());
        out.entry(ent).or_default().push((mask, raw[13..].to_vec()));
    }
    Some(out)
}

/// Prints each differing entity's first mismatch and the totals.
pub fn check(dir: &Path, ids: &[(String, u64)], ours: &[(u64, u32, Vec<u8>)]) {
    let Some(want) = vanilla(dir) else { return println!("sync vars: no tap.jsonl") };
    let mut got = Sends::new();
    for (ent, mask, v) in ours {
        got.entry(*ent).or_default().push((*mask, v.clone()));
    }
    let (mut same, mut total) = (0, 0);
    for (tag, id) in ids {
        let (w, g) = (want.get(id).map_or(&[][..], |v| v), got.get(id).map_or(&[][..], |v| v));
        if w.is_empty() && g.is_empty() {
            continue;
        }
        total += 1;
        if w == g {
            same += 1;
            continue;
        }
        let at = w.iter().zip(g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
        println!("!! sync {tag}: vanilla {} sends, ours {}; first differ at {at}: vanilla {:?} ours {:?}", w.len(), g.len(), w.get(at), g.get(at));
    }
    println!("sync var check: {same}/{total} entities' PackedSyncVar sends identical");
}
