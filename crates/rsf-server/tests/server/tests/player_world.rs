//! Player world check (docs/server/NPCS.md § Player world check): data/scenarios/player-world.txt
//! on ours as deterministic vanilla ran it (`RSF_PLAYER_WORLD`, default out/vectors/playerw1/server.log).
//! Each `rsf.call` reply and each `rsf.dumpplayer` line (`scenario::player::dump`) against vanilla's;
//! a differing clock field prints both values and their gap, so a wrong domain reads as the boot
//! offset (SimTime vs `Time.time`) or 3600 s (`realtimeSinceStartup`). `task player:world`.

use std::collections::BTreeMap;

use crate::scenario::player::PlayerDumps;

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
const FIELDS_P: [&str; 4] = ["playerFlags", "sleepStartTime", "lastWoundedStartTime", "lastFallTime"];
const FIELDS_A: [&str; 3] = ["nextAttackTime", "nextReloadTime", "startReloadTime"];

/// Vanilla's dumps: `(frame, lines after "plw ")`; a block closes at its `rsf.dumpplayer` reply.
fn vanilla_dumps(log: &str) -> Vec<(u32, Vec<String>)> {
    let (mut out, mut cur) = (Vec::new(), Vec::new());
    for l in log.lines() {
        if let Some((_, r)) = l.split_once("[rsf-tap] scenario f").filter(|(_, r)| r.contains(": rsf.dumpplayer")) {
            out.push((r.split_once(':').and_then(|(f, _)| f.parse().ok()).unwrap_or(0), std::mem::take(&mut cur)));
        } else if let Some((_, r)) = l.split_once("[rsf-tap] plw ") {
            cur.push(r.trim().to_owned());
        }
    }
    out
}

/// Vanilla's `rsf.call` replies: `(frame, command, reply)`.
fn vanilla_calls(log: &str) -> Vec<(u32, String, String)> {
    log.lines()
        .filter_map(|l| l.split_once("[rsf-tap] scenario f")?.1.split_once(": "))
        .filter(|(_, r)| r.starts_with("rsf.call "))
        .filter_map(|(f, r)| {
            let (cmd, reply) = r.split_once(" -> ")?;
            Some((f.parse().ok()?, cmd.trim().to_owned(), norm(reply)))
        })
        .collect()
}

/// A void call's reply: vanilla's `rsf.call X -> ` is ours' `rsf.call X`.
fn norm(reply: &str) -> String {
    reply.trim().trim_end_matches(" ->").to_owned()
}

fn bits(s: &str) -> Option<f32> {
    s.strip_prefix("0x").and_then(|h| u32::from_str_radix(h, 16).ok()).map(f32::from_bits)
}

/// `field vanilla/ours` (with the gap for two finite clock values).
fn show(name: &str, v: &str, o: &str) -> String {
    match (bits(v), bits(o)) {
        (Some(a), Some(b)) if a.is_finite() && b.is_finite() => format!("{name} {a}/{b} (ours {:+})", b - a),
        (Some(a), Some(b)) => format!("{name} {a}/{b}"),
        _ => format!("{name} {v}/{o}"),
    }
}

#[test]
#[ignore = "needs out/truth/26139947, the m2 map, the install and a vanilla player-world run"]
fn player_clocks_match_vanilla() {
    let path = std::env::var("RSF_PLAYER_WORLD").unwrap_or_else(|_| format!("{OUT}/vectors/playerw1/server.log"));
    let log = std::fs::read_to_string(&path).expect("vanilla server.log");
    let dir = std::path::Path::new(&path).parent().unwrap();
    let end = std::fs::read_to_string(dir.join("det-done.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()?.get("frames")?.as_u64()).unwrap_or(0);
    let mut h = super::event_world::run_scenario_until(&log, dir, |_| {}, |w| w.insert_resource(PlayerDumps::default()), end as u32);
    let w = h.sim.world_mut();
    let ours_calls: Vec<(u32, String, String)> = w.resource::<crate::scenario::Scenario>().replies().iter().filter(|(_, c, _)| c.starts_with("rsf.call ")).map(|(f, c, r)| (*f, c.clone(), norm(r))).collect();
    let ours = w.remove_resource::<PlayerDumps>().unwrap().0;

    let want_calls = vanilla_calls(&log);
    let mut calls_same = 0;
    for (v, o) in want_calls.iter().zip(&ours_calls) {
        if v == o {
            calls_same += 1;
        } else {
            println!("!! call f{} {}: {} / ours f{} {}", v.0, v.1, v.2, o.0, o.2);
        }
    }

    let want = vanilla_dumps(&log);
    let (mut same, mut total, mut per_field) = (0, 0, BTreeMap::<String, usize>::new());
    for ((f, v), o) in want.iter().zip(&ours) {
        let by_tag = |d: &[String]| d.iter().map(|l| l.split_whitespace().map(str::to_owned).collect::<Vec<_>>()).filter_map(|a| Some((a.first()?.clone(), a))).collect::<BTreeMap<_, _>>();
        let (v, o) = (by_tag(v), by_tag(o));
        for (tag, a) in &v {
            total += 1;
            let Some(b) = o.get(tag) else {
                println!("!! f{f} {tag}: only vanilla");
                continue;
            };
            let names: &[&str] = match a.get(1).map(String::as_str) {
                Some("P") => &FIELDS_P,
                Some("A") => &FIELDS_A,
                _ => &["Time.time", "realtimeSinceStartup", "unscaledTime"],
            };
            let skip = usize::from(tag != "t") + 1;
            let diff: Vec<String> = (skip..a.len().max(b.len()))
                .filter(|&k| a.get(k) != b.get(k))
                .map(|k| show(names.get(k - skip).unwrap_or(&"?"), a.get(k).map_or("-", |s| s), b.get(k).map_or("-", |s| s)))
                .collect();
            if diff.is_empty() {
                same += 1;
                continue;
            }
            for d in &diff {
                *per_field.entry(format!("{tag}.{}", d.split(' ').next().unwrap_or("?"))).or_default() += 1;
            }
            println!("!! f{f} {tag}: {}", diff.join("; "));
        }
        total += o.keys().filter(|t| !v.contains_key(*t)).count();
    }
    println!("differing tag.field (lines): {per_field:?}");
    println!("player world check: calls {calls_same}/{} (ours {}), dumps {same}/{total} lines identical over {} dumps (ours {})", want_calls.len(), ours_calls.len(), want.len(), ours.len());
    super::event_world::print_unmatched(&h);
    assert_eq!(want.len(), ours.len(), "dump counts differ");
}
