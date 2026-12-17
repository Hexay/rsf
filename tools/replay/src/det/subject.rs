//! A det run judged on its subject, the entities the script touches, for the board's scoped prefix
//! (docs/net/replay/DET.md § Subject). Not gated: the gate stays on the global prefix.
//!
//! The subject is the bot players and every entity their recorded input names as an RPC target
//! (det-input.bin, so vanilla's ids), grown by spawn parent links (`spawndiff::scope`). Per stream:
//! - spawns (takes, parent, position, reparent, kills): the spawn streams cut to the subject;
//! - draws, a proxy: the records carry no entity, so draws whose site's type is in a subject
//!   entity's type chain, compared per frame by site sequence (values shift with any foreign draw);
//! - sends, conn-scoped: the bot connections' entity traffic (`sends::first_conn_scoped`);
//! - state: the end saves' differences on the subject (a count, not a frame).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::Path;

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use serde_json::{Value, json};

use crate::spawndiff::first::First;
use crate::spawndiff::scope;

/// RakNet's ID_NEW_INCOMING_CONNECTION: opens a connection in det-input.bin.
const NEW_CONNECTION: u8 = 19;
/// Type-chain roots every entity shares: a draw there says nothing about the subject.
const ROOTS: [&str; 6] = ["BaseNetworkable", "BaseEntity", "BaseCombatEntity", "DecayEntity", "BaseMonoBehaviour", "FacepunchBehaviour"];

/// The RPC targets in det-input.bin (`frame, ordinal, length` i32s, then the bytes).
pub fn seed(input: &Path) -> Result<HashSet<u64>, String> {
    let raw = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let int = |at: usize| raw.get(at..at + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (mut at, mut ids) = (0, HashSet::new());
    while let (Some(_), Some(_), Some(len)) = (int(at), int(at + 4), int(at + 8)) {
        let Some(body) = raw.get(at + 12..at + 12 + len as usize) else { break };
        at += 12 + len as usize;
        if body.first() == Some(&NEW_CONNECTION) {
            continue;
        }
        if let Ok(Packet::RpcMessage(r)) = Packet::decode(Direction::ClientToServer, body)
            && r.entity != 0
        {
            ids.insert(r.entity);
        }
    }
    Ok(ids)
}

/// The types a subject draw may come from: its prefabs' type chains, roots dropped.
fn types(prefabs: &HashSet<u32>) -> Result<HashSet<String>, String> {
    let p = Path::new(rsf_server::config::DEFAULT_TRUTH).join("entities.json");
    let all: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(all
        .iter()
        .filter(|e| e["prefabID"].as_u64().is_some_and(|id| prefabs.contains(&(id as u32))))
        .flat_map(|e| e["typeChain"].as_array().into_iter().flatten().filter_map(Value::as_str))
        .filter(|t| !ROOTS.contains(t))
        .map(str::to_owned)
        .collect())
}

fn typed<'a>(site: &'a str, types: &HashSet<String>) -> Option<&'a str> {
    site.split_once('.').is_some_and(|(t, _)| types.contains(t)).then_some(site)
}

/// Both draw checks from one read of each side: the proxy (the first frame whose subject-typed draw
/// sites differ) and whether frame `at` is a stream shadow ([`shadow`]).
fn draw_checks(store: &Path, out: &Path, offset: i64, types: &HashSet<String>, at: i64) -> Result<(Option<First>, Option<bool>), String> {
    let mut v: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    let mut v_states: HashSet<[u32; 4]> = HashSet::new();
    let p = store.join("det-rand.jsonl");
    let f = std::fs::File::open(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    for l in BufReader::new(f).lines() {
        let l = l.map_err(|e| format!("{}: {e}", p.display()))?;
        let Ok(r) = serde_json::from_str::<Value>(&l) else { continue };
        let Some(fr) = r["f"].as_i64() else { continue };
        if fr == at
            && let Ok(s0) = serde_json::from_value::<[u32; 4]>(r["s0"].clone())
        {
            v_states.insert(s0);
        }
        if let Some(site) = r["site"].as_str().and_then(|s| typed(s, types)) {
            v.entry(fr).or_default().push(site.to_owned());
        }
    }
    let recs = crate::randdiff::load(&out.join("randlog.jsonl"))?.recs;
    let mut o: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    for r in &recs {
        if let Some(site) = typed(&r.site, types) {
            o.entry(r.frame.unwrap_or(0) as i64 - offset).or_default().push(site.to_owned());
        }
    }
    let ours_first = recs.iter().find(|r| r.frame.is_some_and(|f| f as i64 - offset == at) && r.source.as_deref() != Some("sim")).map(|r| r.s0);
    Ok((proxy_first(&v, &o), shadow(&v_states, ours_first)))
}

/// Frame `at` is a stream shadow when ours' first draw there starts from a state no vanilla draw of
/// that frame had: every unpinned draw downstream then differs whatever the port does.
fn shadow(vanilla: &HashSet<[u32; 4]>, ours_first: Option<[u32; 4]>) -> Option<bool> {
    let s0 = ours_first?;
    (!vanilla.is_empty()).then(|| !vanilla.contains(&s0))
}

fn proxy_first(v: &BTreeMap<i64, Vec<String>>, o: &BTreeMap<i64, Vec<String>>) -> Option<First> {
    // ours' boot draws (frame -1) have no vanilla census: boot is the global draws stream's
    let frames: std::collections::BTreeSet<i64> = v.keys().chain(o.keys()).copied().filter(|&f| f >= 0).collect();
    let none = Vec::new();
    frames.into_iter().find_map(|f| {
        let (a, b) = (v.get(&f).unwrap_or(&none), o.get(&f).unwrap_or(&none));
        (a != b).then(|| {
            let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            let what = format!("proxy (by site type): frame {f} draw {i}: vanilla {} of {} / ours {} of {}", a.get(i).map_or("-", |s| s.as_str()), a.len(), b.get(i).map_or("-", |s| s.as_str()), b.len());
            First { stream: "draws", frame: f, what, context: Vec::new() }
        })
    })
}

fn first_json(f: &First) -> Value {
    json!({ "stream": f.stream, "frame": f.frame, "what": f.what })
}

/// report.json `det.subject`. `frames` is the run's frame count (a prefix with no divergence).
pub fn judge(store: &Path, out: &Path, offset: i64, frames: i64, pool: &Names, end: (&Path, &Path, &Path)) -> Result<Value, String> {
    let input = store.join("det-input.bin");
    if !input.is_file() {
        return Ok(json!({ "ids": 0 }));
    }
    let s = scope::subject(&store.join("det-spawns.jsonl"), &out.join("det-spawns.jsonl"), offset, 0.01, pool, &seed(&input)?)?;
    if s.ids.is_empty() {
        return Ok(json!({ "ids": 0 }));
    }
    // the proxy and conn-scoped columns aren't entity-scoped: reported beside the prefix, not in it
    let prefix = s.firsts.iter().map(|f| f.frame.max(0)).min().unwrap_or(frames);
    let (draws, shadow) = draw_checks(store, out, offset, &types(&s.prefabs)?, prefix)?;
    let sends = super::sends::first_conn_scoped(store, out)?.first;
    let ours_of: HashMap<u64, u64> = s.ours.iter().filter(|(v, _)| s.ids.contains(v)).map(|(&v, &o)| (v, o)).collect();
    let state = crate::statediff::strict_scoped(end.0, end.1, end.2, pool, &s.ids, &ours_of)?;
    Ok(json!({
        "ids": s.ids.len(),
        "prefix": prefix,
        "stream_shadow": shadow,
        "streams": s.firsts.iter().map(first_json).collect::<Vec<_>>(),
        "draws_proxy": draws.as_ref().map(first_json),
        "sends_conn": sends.as_ref().map(first_json),
        "state_diffs": state.totals.differences,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seed_is_every_rpc_target_in_the_input() {
        let rec = |body: &[u8]| [&0i32.to_le_bytes()[..], &0i32.to_le_bytes(), &(body.len() as i32).to_le_bytes(), body].concat();
        let rpc = |id: u64| [&[rsf_net::MessageType::RPCMessage.wire()][..], &id.to_le_bytes(), &5u32.to_le_bytes()].concat();
        let bin = [rec(&[NEW_CONNECTION, 1, 2]), rec(&rpc(21746)), rec(&rpc(0)), rec(&rpc(30001))].concat();
        let p = std::env::temp_dir().join(format!("subject-seed-{}.bin", std::process::id()));
        std::fs::write(&p, bin).unwrap_or_else(|e| panic!("{e}"));
        let got = seed(&p);
        _ = std::fs::remove_file(&p);
        assert_eq!(got, Ok(HashSet::from([21746, 30001])));
    }

    #[test]
    fn a_frame_is_a_stream_shadow_when_ours_starts_from_a_state_vanilla_never_had_there() {
        let v = HashSet::from([[1, 2, 3, 4], [5, 6, 7, 8]]);
        assert_eq!(shadow(&v, Some([5, 6, 7, 8])), Some(false));
        assert_eq!(shadow(&v, Some([2420232839, 1, 2, 3])), Some(true));
        assert_eq!(shadow(&v, None), None);
        assert_eq!(shadow(&HashSet::new(), Some([1, 2, 3, 4])), None);
    }
}
