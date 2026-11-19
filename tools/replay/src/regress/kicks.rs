//! `kicked` counts ours' kicks that vanilla's window did not have: each of ours' kicked
//! connections pairs with an unused in-window kick of vanilla's (`vanilla.log`, botfarm's slice)
//! of the same user and reason. A window without its vanilla.log pairs nothing (every kick counts).

use std::path::Path;

use serde_json::Value;

/// One kick: the user's SteamID (when known) and the reason.
pub type Kick = (Option<u64>, String);

pub const VANILLA_LOG: &str = "vanilla.log";

/// Copies the source window's `vanilla.log` into an entry's store pinned without one, so its
/// pairing outlives a pruned botfarm run, then reads vanilla's kicks from the store's.
pub fn keep_and_read_vanilla(store: &Path, source: &str) -> Vec<Kick> {
    let kept = store.join(VANILLA_LOG);
    if !kept.exists() {
        let tmp = store.join(format!(".{VANILLA_LOG}.{}", std::process::id()));
        if std::fs::copy(Path::new(source).join(VANILLA_LOG), &tmp).is_ok() {
            _ = std::fs::rename(&tmp, &kept);
        }
        _ = std::fs::remove_file(&tmp);
    }
    std::fs::read_to_string(kept).map(|t| t.lines().filter_map(parse).collect()).unwrap_or_default()
}

/// `127.0.0.1:56504/76561190000000001/rsfbot1 kicked: RPC Error in Server_RemoveSavedNumber`.
fn parse(line: &str) -> Option<Kick> {
    let (who, reason) = line.split_once(" kicked: ")?;
    let user = who.split('/').nth(1).and_then(|s| s.parse().ok());
    Some((user, reason.trim().to_owned()))
}

/// Ours' kicks in a multi report.json (`connections[].report.kicked`).
pub fn ours(report: &Value) -> Vec<Kick> {
    let conns = report["connections"].as_array().map_or(&[][..], Vec::as_slice);
    conns.iter().filter_map(|c| Some((c["userid"].as_u64(), c["report"]["kicked"].as_str()?.trim().to_owned()))).collect()
}

/// How many of `ours` pair with a distinct `vanilla` kick (same reason; same user when both know it).
pub fn matched(ours: &[Kick], vanilla: &[Kick]) -> usize {
    let mut used = vec![false; vanilla.len()];
    ours.iter()
        .filter(|(u, r)| {
            let hit = vanilla.iter().enumerate().position(|(i, (vu, vr))| !used[i] && vr == r && (u.is_none() || vu.is_none() || u == vu));
            hit.map(|i| used[i] = true).is_some()
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_kick_lines_parse_and_pair_once_per_user_and_reason() {
        let log = "noise\n127.0.0.1:56504/76561190000000001/rsfbot1 kicked: RPC Error in Server_RemoveSavedNumber\n";
        let v: Vec<Kick> = log.lines().filter_map(parse).collect();
        assert_eq!(v, [(Some(76561190000000001), "RPC Error in Server_RemoveSavedNumber".to_owned())]);
        let k = |u: u64, r: &str| (Some(u), r.to_owned());
        let rpc = "RPC Error in Server_RemoveSavedNumber";
        assert_eq!(matched(&[k(76561190000000001, rpc)], &v), 1);
        assert_eq!(matched(&[k(76561190000000001, rpc), k(76561190000000001, rpc)], &v), 1, "one vanilla kick pairs once");
        assert_eq!(matched(&[k(76561190000000002, rpc)], &v), 0, "other user");
        assert_eq!(matched(&[k(76561190000000001, "Kicked: AntiHack")], &v), 0, "other reason");
    }

    #[test]
    fn ours_reads_kicked_connections_of_a_report() {
        let r = serde_json::json!({"connections": [
            {"userid": 5, "report": {"kicked": "RPC Error in X"}},
            {"userid": 6, "report": {"kicked": null}},
        ]});
        assert_eq!(ours(&r), [(Some(5), "RPC Error in X".to_owned())]);
    }
}
