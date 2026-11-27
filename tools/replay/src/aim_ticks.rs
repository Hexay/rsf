//! BallistaGun's wall-clock aim timing — the `aim` records of `rand.jsonl` (tools/tap
//! AimTickTap) — into the pins' `ballista_ticks`: per rider, each `RotateBallista` vanilla's
//! `ServerTick` ran, with its pins-clock time, its `dt` and how many of the rider's
//! `UpdateManualAim` calls in the life came before it (rsf_server::vehicle::ballista::tick_pins).
//! Also `ballista_sends`: when the stream shows the rider's gun's `CLIENT_ReceiveAimDir`.
//! Riderless ticks go with their Ballista's `vehicle_tracks` entry (`gun_ticks`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use serde::{Deserialize, Serialize};

use crate::plan::{Life, Plan};

#[derive(Debug, Clone, Deserialize)]
pub struct Rec {
    pub t: f64,
    /// `tick` (RotateBallista) or `input` (UpdateManualAim).
    pub aim: String,
    /// The gun's net id.
    #[serde(default)]
    pub ent: u64,
    /// The rider's SteamID; 0 when none.
    pub user: u64,
    /// The tick's dt, f32 bits.
    #[serde(default)]
    pub dt: Option<u32>,
}

/// Same-frame copies of one group send (one per receiving connection).
const SAME_SEND: f64 = 0.001;

/// Per rider, the pins-clock times of every `CLIENT_ReceiveAimDir` of a gun it rode in the life:
/// its `SendAimDir` invoke's sends (vanilla jitters that invoke off the global `Random` stream;
/// rsf_server::vehicle::ballista `frame`), plus other immediate ones, which re-send nothing.
/// `OnPlayerMounted`'s send — the gun's first after the snapshot showing a player on it, with no
/// `ServerTick` invoke between (that RPC handler runs before the frame's invokes; up to 8 ms
/// apart in a long frame) — is left out: ours sends it at its own mount, and the pin, due a sim
/// frame later when ours mounted at the frame's start, re-sent an aim the rider had moved since.
pub fn sends(recs: &[Rec], plan: &Plan, life: &Life, names: &Names) -> BTreeMap<String, Vec<f64>> {
    let mut guns: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    let mut ticks: HashMap<u64, Vec<f64>> = HashMap::new();
    for r in recs.iter().filter(|r| r.ent != 0) {
        if r.user != 0 {
            guns.entry(r.user).or_default().insert(r.ent);
        }
        if r.aim == "tick" {
            ticks.entry(r.ent).or_default().push(r.t - plan.session.start);
        }
    }
    let ticked = |gun: u64, a: f64, b: f64| ticks.get(&gun).is_some_and(|v| v.iter().any(|&t| a < t && t < b));
    let (mut seat_of, mut mounted_at) = (HashMap::<u64, u64>::new(), HashMap::<u64, f64>::new());
    let mut skipped: HashMap<u64, f64> = HashMap::new();
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        if let Some(Packet::Entities(e)) = p.packet()
            && let Some(bp) = &e.entity.base_player
            && seat_of.insert(bp.userid, bp.mounted.0) != Some(bp.mounted.0)
            && bp.mounted.0 != 0
        {
            mounted_at.insert(bp.mounted.0, p.t);
        }
        let Some(Packet::RpcMessage(m)) = p.packet()else { continue };
        if !names.get(m.name_id).eq_ignore_ascii_case("client_receiveaimdir") {
            continue;
        }
        if let Some(at) = mounted_at.remove(&m.entity)
            && !ticked(m.entity, at, p.t)
        {
            skipped.insert(m.entity, p.t);
        }
        if skipped.get(&m.entity).is_some_and(|&s| p.t - s <= SAME_SEND) || p.t < life.finish_loading || p.t >= life.end {
            continue;
        }
        let t = p.t - life.finish_loading;
        for (user, _) in guns.iter().filter(|(_, g)| g.contains(&m.entity)) {
            let v = out.entry(user.to_string()).or_default();
            if v.last().is_none_or(|&l| t - l > SAME_SEND) {
                v.push(t);
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TickPin {
    pub t: f64,
    pub after: u32,
    pub dt: u32,
}

/// The `aim` records of `rand.jsonl` next to `capture`; empty when there is none.
pub fn load(capture: &str) -> Result<Vec<Rec>, String> {
    let path = Path::new(capture).with_file_name("rand.jsonl");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.contains("\"aim\""))
        .map(|(i, l)| serde_json::from_str(l).map_err(|e| format!("{}:{}: {e}", path.display(), i + 1)))
        .collect()
}

/// Per rider (userid as a string: the pins file's keys), the life's ticks in order.
pub fn for_life(recs: &[Rec], plan: &Plan, life: &Life) -> BTreeMap<String, Vec<TickPin>> {
    since(recs, plan.session.start, life)
}

/// The life's riderless ticks (a moving Ballista turns its gun): `(gun net id, life time, dt)`.
pub fn unridden(recs: &[Rec], plan: &Plan, life: &Life) -> Vec<(u64, f64, u32)> {
    recs.iter()
        .filter(|r| r.user == 0 && r.aim == "tick")
        .filter_map(|r| Some((r.ent, r.t - plan.session.start, r.dt?)))
        .filter(|&(_, t, _)| t >= life.finish_loading && t < life.end)
        .map(|(e, t, dt)| (e, t - life.finish_loading, dt))
        .collect()
}

/// `for_life` with the session's start (unix seconds).
fn since(recs: &[Rec], start: f64, life: &Life) -> BTreeMap<String, Vec<TickPin>> {
    let mut inputs: BTreeMap<u64, u32> = BTreeMap::new();
    let mut out: BTreeMap<String, Vec<TickPin>> = BTreeMap::new();
    for r in recs.iter().filter(|r| r.user != 0) {
        let t = r.t - start;
        if t < life.finish_loading || t >= life.end {
            continue;
        }
        let n = inputs.entry(r.user).or_default();
        match (r.aim.as_str(), r.dt) {
            ("input", _) => *n += 1,
            ("tick", Some(dt)) => {
                out.entry(r.user.to_string()).or_default().push(TickPin { t: t - life.finish_loading, after: *n, dt })
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t: f64, aim: &str, user: u64, dt: Option<u32>) -> Rec {
        Rec { t, aim: aim.into(), ent: 0, user, dt }
    }

    #[test]
    fn ticks_count_the_riders_inputs_in_the_life() {
        let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 1.0, end: 10.0, end_reason: "test", dead: false };
        let recs = [
            rec(100.5, "input", 7, None),
            rec(101.5, "tick", 7, Some(5)),
            rec(101.6, "input", 7, None),
            rec(101.7, "tick", 0, Some(9)),
            rec(101.8, "input", 8, None),
            rec(101.9, "tick", 7, Some(6)),
            rec(111.0, "tick", 7, Some(7)),
        ];
        let got = since(&recs, 100.0, &life);
        assert_eq!(got.len(), 1);
        let p = &got["7"];
        assert_eq!(p.iter().map(|x| (x.after, x.dt)).collect::<Vec<_>>(), [(0, 5), (1, 6)]);
        assert!((p[0].t - 0.5).abs() < 1e-9);
    }
}
