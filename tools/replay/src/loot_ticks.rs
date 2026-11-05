//! `loot` clock ticks for captures whose tap predates ClockTap's `loot` hook: each vanilla
//! `LootContainer.SpawnLoot` call (rand.jsonl, the state around it) ends with the refresh
//! countdown's `Random.Range`, so the state before that last draw is recovered from the call's
//! `s1` and goes out as the tick's `s0`; the container is the `LootContainer.SpawnLoot` probe
//! record (probe.jsonl, `ent`) that opened the call. Calls in capped probe seconds have none and
//! are skipped.

use std::path::Path;

use crate::clock_ticks::Rec;
use crate::draws::Rec as Draw;

const SITE: &str = "LootContainer.SpawnLoot";
/// Longest SpawnLoot call: a probe record further back is another call's.
const MAX_CALL: f64 = 0.05;

/// The xorshift128 state one draw before `s1` (Unity's `Random`): `s1 = [y, z, w, w']` with
/// `w' = w ^ (w >> 19) ^ t ^ (t >> 8)`, `t = x ^ (x << 11)`; both shifts invert.
pub fn before_last_draw(s1: [u32; 4]) -> [u32; 4] {
    let [y, z, w, w2] = s1;
    let k = w2 ^ w ^ (w >> 19);
    let t = k ^ (k >> 8) ^ (k >> 16) ^ (k >> 24);
    let x = t ^ (t << 11) ^ (t << 22);
    [x, y, z, w]
}

#[derive(serde::Deserialize)]
struct Probe {
    t: f64,
    #[serde(default)]
    ent: Option<u64>,
}

/// SpawnLoot probe records beside `capture` (their `t` warped by `at`).
fn probes(capture: &str, at: impl Fn(f64) -> f64) -> Vec<Probe> {
    let path = Path::new(capture).with_file_name("probe.jsonl");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let needle = format!("\"fn\":\"{SITE}\"");
    let mut out: Vec<Probe> = text.lines().filter(|l| l.contains(&needle)).filter_map(|l| serde_json::from_str(l).ok()).collect();
    out.iter_mut().for_each(|p| p.t = at(p.t));
    out
}

/// The derived `loot` records, none when `clocks` has the hook's own or nothing to place them on
/// vanilla's clock (`tt`).
pub fn derive(capture: &str, clocks: &[Rec], draws: &[Draw], at: impl Fn(f64) -> f64) -> Vec<Rec> {
    let frames: Vec<(f64, f32)> = clocks.iter().filter_map(|r| Some((r.t, f32::from_bits(r.tt?)))).collect();
    if frames.is_empty() || clocks.iter().any(|r| r.clock == "loot") {
        return Vec::new();
    }
    let probes = probes(capture, at);
    let calls: Vec<&Draw> = draws.iter().filter(|d| d.site == SITE).collect();
    let mut out = Vec::new();
    for (i, d) in calls.iter().enumerate() {
        let prev = i.checked_sub(1).map_or(f64::NEG_INFINITY, |j| calls[j].t);
        let k = probes.partition_point(|p| p.t <= d.t);
        let Some(ent) = k.checked_sub(1).map(|j| &probes[j]).filter(|p| p.t > prev && d.t - p.t <= MAX_CALL).and_then(|p| p.ent) else {
            continue;
        };
        // The call's frame: the latest one recorded by then (records are written inside frames).
        let Some(tt) = frames.iter().filter(|f| f.0 <= d.t).map(|f| f.1).max_by(f32::total_cmp) else {
            continue;
        };
        out.push(Rec { t: d.t, tt: Some(tt.to_bits()), clock: "loot".into(), ent: Some(ent), s0: Some(before_last_draw(d.s1)), ..Default::default() });
    }
    tracing::info!("{} loot countdown ticks from SpawnLoot draws", out.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsf_server::rand::UnityRandom;

    #[test]
    fn the_state_before_the_last_draw_is_recovered() {
        let s0 = [0x1234_5678, 0x9abc_def0, 0x0fed_cba9, 0x8765_4321];
        let mut g = UnityRandom::from_state(s0);
        g.next_u32();
        g.next_u32();
        let mid = g.s;
        g.next_u32();
        assert_eq!(before_last_draw(g.s), mid);
    }
}
