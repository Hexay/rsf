//! World-system ticks whose phase the save does not carry — the `clock` records of `rand.jsonl`
//! (tools/tap ClockTap) — into the pins' `clock_ticks`: per kind, per entity net id (`spoil`: item
//! uid), each tick on the pins' clock in recorded order (rsf_server::clocks). `recorded` tells a
//! capture whose tap had the hooks from an older one (no ticks: ours leaves those clocks alone).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Rec {
    pub t: f64,
    #[serde(default)]
    pub tt: Option<u32>,
    pub clock: String,
    #[serde(default)]
    pub ent: Option<u64>,
    /// A batch of one frame's jobs with one dt (spoil, needs), with `flags` per id (needs).
    #[serde(default)]
    pub ids: Vec<u64>,
    #[serde(default)]
    pub flags: Vec<u8>,
    #[serde(default)]
    pub dt: Option<u32>,
    #[serde(default)]
    pub s0: Option<[u32; 4]>,
    #[serde(default)]
    pub aim0: Option<[u32; 3]>,
    #[serde(default)]
    pub target0: Option<[u32; 3]>,
    #[serde(default)]
    pub fwd: Option<[u32; 3]>,
    #[serde(default)]
    pub target: Option<[u32; 3]>,
    #[serde(default)]
    pub max: Option<u32>,
    #[serde(default)]
    pub unsaved: Option<[u32; 3]>,
    /// relations: the player's SteamID (keys its ticks instead of `ent`) and realtime.
    #[serde(default)]
    pub user: Option<u64>,
    #[serde(default)]
    pub rt: Option<u32>,
    /// frames: one run of consecutive frames' `Time.deltaTime` (f32 bits).
    #[serde(default)]
    pub dts: Vec<u32>,
    /// entity_decay: `decayVariance` (f32 bits).
    #[serde(default)]
    pub var: Option<u32>,
    /// herd_state / overgraze (HerdTap): the pose then; herd_state's FSM state; herd_flag's
    /// entity flag and value.
    #[serde(default)]
    pub pos: Option<[u32; 3]>,
    #[serde(default)]
    pub rot: Option<[u32; 3]>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub bit: Option<i32>,
    #[serde(default)]
    pub on: Option<bool>,
}

/// One tick as the server reads it (`rsf_server::clocks::pins::Tick`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Tick {
    pub t: f64,
    /// Vanilla's `Time.time` (f32 bits).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tt: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dt: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub s0: Option<[u32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aim0: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target0: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fwd: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsaved: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rt: Option<u32>,
    /// save_rt: how many `frames` dts the file holds before this record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fi: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub var: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rot: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
}

/// The `clock` records of `rand.jsonl` next to `capture`, in file order; empty when there is none.
pub fn load(capture: &str) -> Result<Vec<Rec>, String> {
    let path = Path::new(capture).with_file_name("rand.jsonl");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.contains("\"clock\""))
        .map(|(i, l)| serde_json::from_str(l).map_err(|e| format!("{}:{}: {e}", path.display(), i + 1)))
        .collect()
}

/// (t, `Time.time`) of every record with a game time, in file order.
pub fn frames(recs: &[Rec]) -> Vec<(f64, f32)> {
    recs.iter().filter_map(|r| Some((r.t, f32::from_bits(r.tt?)))).collect()
}

/// A call's frame time: the latest one recorded by `t` (records are written inside frames).
pub fn time_at(frames: &[(f64, f32)], t: f64) -> Option<f32> {
    frames.iter().filter(|f| f.0 <= t).map(|f| f.1).max_by(f32::total_cmp)
}

/// `turret_send` runs join their turret's `turret` ticks (no `dt`). Every record is kept, before
/// the window's start too: the server drops those its start save holds (by `tt`). Records
/// without `tt` (the first ClockTap) are ignored; `terrain` goes to `terrain_gate`. `frames` runs
/// join into one `frames` list (rsf_server::clocks::frame_dts), each `save_rt` marked with its
/// place in it (`fi`).
pub fn clock_ticks(recs: &[Rec], origin: f64) -> Value {
    let recs: Vec<&Rec> = recs.iter().filter(|r| r.tt.is_some() && r.clock != "terrain").collect();
    let mut out: BTreeMap<&str, BTreeMap<String, Vec<Tick>>> = BTreeMap::new();
    let mut frames: Vec<u32> = Vec::new();
    let mut runs: Vec<[u32; 2]> = Vec::new();
    for r in &recs {
        if r.clock == "frames" {
            runs.extend(r.tt.map(|tt| [u32::try_from(frames.len()).unwrap_or(u32::MAX), tt]));
            frames.extend(&r.dts);
            continue;
        }
        let kind = if r.clock == "turret_send" { "turret" } else { r.clock.as_str() };
        let fi = (kind == "save_rt").then(|| u32::try_from(frames.len()).unwrap_or(u32::MAX));
        let per = out.entry(kind).or_default();
        let t = r.t - origin;
        if let Some(ent) = r.ent.or(r.user) {
            let tick = Tick {
                t,
                tt: r.tt,
                dt: r.dt,
                s0: r.s0,
                aim0: r.aim0,
                target0: r.target0,
                fwd: r.fwd,
                target: r.target,
                max: r.max,
                unsaved: r.unsaved,
                rt: r.rt,
                fi,
                var: r.var,
                flags: r.flags.first().copied(),
                pos: r.pos,
                rot: r.rot,
                state: r.state.clone(),
                bit: r.bit,
                on: r.on,
            };
            per.entry(ent.to_string()).or_default().push(tick);
        }
        for (i, id) in r.ids.iter().enumerate() {
            let tick = Tick { t, tt: r.tt, dt: r.dt, flags: r.flags.get(i).copied(), ..Default::default() };
            per.entry(id.to_string()).or_default().push(tick);
        }
    }
    let mut v = json!(out);
    v["recorded"] = json!(!recs.is_empty());
    if !frames.is_empty() {
        v["frames"] = json!(frames);
        v["frame_runs"] = json!(runs);
    }
    v
}

/// EnvSync's `dateTime` as vanilla networked it (`ServerToClient` Entities of `packets`, warped
/// unix seconds), each value once at its first send, with the index in `frames` of vanilla's
/// frame then (`anchor`: warped − `Time.time`, `warp::wall_offsets`' first offset). Pins
/// `clock_ticks.tod` (rsf_server::metabolism::tod_phase).
pub fn tod_samples<'a>(recs: &[Rec], packets: impl Iterator<Item = (f64, &'a rsf_net::Packet)>, anchor: f64) -> Vec<(u32, i64)> {
    let mut tts = Vec::new();
    for r in recs.iter().filter(|r| r.clock == "frames") {
        let Some(tt) = r.tt else { continue };
        let mut t = f64::from(f32::from_bits(tt));
        for (i, &d) in r.dts.iter().enumerate() {
            if i > 0 {
                t += f64::from(f32::from_bits(d));
            }
            tts.push(t);
        }
    }
    let mut out: Vec<(u32, i64)> = Vec::new();
    for (t, p) in packets {
        let rsf_net::Packet::Entities(e) = p else { continue };
        let Some(dt) = e.entity.environment.as_ref().map(|env| env.date_time) else { continue };
        let k = tts.partition_point(|&tt| tt <= t - anchor);
        if k > 0 && !out.iter().any(|&(_, v)| v == dt) {
            out.push((u32::try_from(k - 1).unwrap_or(u32::MAX), dt));
        }
    }
    out
}

/// `save_rt` of each replayed player keyed by its SteamID: a player the window created has
/// another net id in ours (`rsf_server::clocks::save_clock::player_save_realtime`).
pub fn by_user(save_rt: &Value, own: impl Iterator<Item = (u64, u64)>) -> Value {
    let mut out = serde_json::Map::new();
    for (net, user) in own {
        if let Some(q) = save_rt.get(net.to_string()) {
            out.insert(user.to_string(), q.clone());
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t: f64, clock: &str, ent: Option<u64>, ids: Vec<u64>, dt: Option<u32>) -> Rec {
        Rec { t, tt: Some(1), clock: clock.into(), ent, ids, dt, ..Default::default() }
    }

    #[test]
    fn sends_join_their_turret_and_batches_split_per_id_on_the_pins_clock() {
        let mut needs = rec(11.0, "needs", None, vec![9, 12], Some(2));
        needs.flags = vec![1, 10];
        let recs = [rec(10.5, "turret", Some(7), vec![], Some(1)), rec(10.6, "turret_send", Some(7), vec![], None), needs];
        let v = clock_ticks(&recs, 10.0);
        assert_eq!(v["turret"]["7"].as_array().map(Vec::len), Some(2));
        assert_eq!(v["turret"]["7"][1]["dt"], Value::Null);
        assert_eq!(v["needs"]["12"][0], json!({"t": 1.0, "tt": 1, "dt": 2, "flags": 10}));
        assert_eq!(v["recorded"], json!(true));
        let horse = Rec { max: Some(5), unsaved: Some([1, 2, 3]), ..rec(12.0, "horse_decay", Some(3), vec![], None) };
        assert_eq!(clock_ticks(&[horse], 10.0)["horse_decay"]["3"][0], json!({"t": 2.0, "tt": 1, "max": 5, "unsaved": [1, 2, 3]}));
        let rel = Rec { user: Some(76), rt: Some(9), ..rec(13.0, "relations", None, vec![], Some(4)) };
        assert_eq!(clock_ticks(&[rel], 10.0)["relations"]["76"][0], json!({"t": 3.0, "tt": 1, "dt": 4, "rt": 9}));
        let frames = |dts: Vec<u32>| Rec { dts, ..rec(14.0, "frames", None, vec![], None) };
        let save = Rec { rt: Some(8), ..rec(15.0, "save_rt", Some(5), vec![], None) };
        let v = clock_ticks(&[frames(vec![1, 2]), save.clone(), frames(vec![3]), save], 10.0);
        assert_eq!(v["frames"], json!([1, 2, 3]));
        assert_eq!(v["frame_runs"], json!([[0, 1], [2, 1]]));
        assert_eq!(v["save_rt"]["5"][1], json!({"t": 5.0, "tt": 1, "rt": 8, "fi": 3}));
        let state = Rec { pos: Some([1, 2, 3]), rot: Some([4, 5, 6]), state: Some("Graze".into()), ..rec(14.0, "herd_state", Some(5), vec![], None) };
        assert_eq!(clock_ticks(&[state], 10.0)["herd_state"]["5"][0], json!({"t": 4.0, "tt": 1, "pos": [1, 2, 3], "rot": [4, 5, 6], "state": "Graze"}));
        let flag = Rec { bit: Some(0x10000), on: Some(true), ..rec(15.0, "herd_flag", Some(5), vec![], None) };
        assert_eq!(clock_ticks(&[flag], 10.0)["herd_flag"]["5"][0], json!({"t": 5.0, "tt": 1, "bit": 65536, "on": true}));
        let old = Rec { tt: None, ..recs[0].clone() };
        assert_eq!(clock_ticks(&[old], 0.0)["recorded"], json!(false));
    }
}
