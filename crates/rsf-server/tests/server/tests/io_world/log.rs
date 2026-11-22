//! Vanilla's side of the world check, read off its server.log: the scenario as it ran, and each
//! `rsf.dumpio` block's `[rsf-tap] io|ent|turret` lines (tools/tap/src/Scenario.cs).

use std::collections::BTreeMap;

/// `(type, currentEnergy, flags, rustWattSeconds bits)` by tag.
pub type State = BTreeMap<String, (String, i32, i32, u32)>;

/// One dump's `ent` and `turret` lines (fields after the tag) by `(kind, tag)`.
pub type Block = BTreeMap<(String, String), Vec<String>>;

pub fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

/// The last dump's `io` lines.
pub fn io_state(log: &str) -> State {
    log.lines()
        .filter_map(|l| l.split_once("[rsf-tap] io ").map(|(_, r)| r))
        .filter_map(|r| {
            let a: Vec<&str> = r.split_whitespace().collect();
            Some((a[0].to_owned(), (a[1].to_owned(), a[2].parse().ok()?, a[3].parse().ok()?, hex(a.get(4)?)?)))
        })
        .collect()
}

/// Every dump's `ent`/`turret` lines; a block closes at its `rsf.dumpio` reply.
pub fn blocks(log: &str) -> Vec<Block> {
    let (mut out, mut cur) = (Vec::new(), Block::new());
    for l in log.lines() {
        if l.contains("[rsf-tap] scenario f") && l.contains(": rsf.dumpio") {
            out.push(std::mem::take(&mut cur));
            continue;
        }
        for kind in ["ent", "turret"] {
            if let Some((_, r)) = l.split_once(&format!("[rsf-tap] {kind} ")) {
                let mut a = r.split_whitespace().map(str::to_owned);
                if let Some(tag) = a.next() {
                    cur.insert((kind.to_owned(), tag), a.collect());
                }
            }
        }
    }
    out
}

/// A tag's first `ent` line: where vanilla put it (pose bits, health, userID).
pub fn first_ent<'a>(blocks: &'a [Block], tag: &str) -> Option<&'a Vec<String>> {
    blocks.iter().find_map(|b| b.get(&("ent".to_owned(), tag.to_owned())).filter(|v| v[0] != "gone"))
}

/// The scenario as vanilla ran it (`[rsf-tap] scenario f<N>: <cmd> -> <reply>`): its step sort is
/// unstable, so same-frame lines (and the spawns' net id order) follow the log, not the file.
/// A spawn's reply (`rsf.spawn <tag> = <id>`) gives vanilla's net id.
pub fn executed(log: &str) -> Vec<(u32, (String, Option<u64>))> {
    log.lines()
        .filter_map(|l| l.split_once("[rsf-tap] scenario f").map(|(_, r)| r))
        .filter_map(|r| {
            let (f, rest) = r.split_once(": ")?;
            let (cmd, reply) = rest.split_once(" -> ").unwrap_or((rest, ""));
            // ours' rsf.end exits the process: an in-process check would end without its report
            if cmd.trim() == "rsf.end" {
                return None;
            }
            let id = cmd.starts_with("rsf.spawn").then(|| reply.rsplit_once(" = ")?.1.trim().parse().ok()).flatten();
            Some((f.parse().ok()?, (cmd.trim().to_owned(), id)))
        })
        .collect()
}
