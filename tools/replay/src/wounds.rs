//! rsf.pins `start_health` / `wounded_before` / `saved_wounds` / `hostile_before` (rsf_server::combat::pins):
//! what a window's save cannot carry about a player's wounding and hostility (PlayerState).

use std::collections::BTreeMap;

use capdiff::names::Names;
use rsf_net::{Direction, Packet};

use crate::group::{Group, Member};
use crate::npc_hits::SAME_FRAME;
use crate::plan::{self, DEAD, SLEEPING, WOUNDED};
use crate::probes::{Rec, player_users};

/// `server.rewounddelay`.
const REWOUND_DELAY: f64 = 60.0;
/// `MarkHostileFor`'s default duration.
const HOSTILE_SECONDS: f64 = 60.0;

/// Per userid, the pins'-clock end of a hostility window vanilla's PlayerState carried into the
/// recording: a `SetHostileLength(d)` at `t` with `t + d − 60 < 0` (a mark in the window lasts
/// ≥ 60 s from it, so this one was marked before). The last such RPC before the first in-window
/// mark, per user.
pub fn hostile_before(g: &Group, names: &Names) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for m in &g.members {
        let own = m.plan.session.own_id;
        let ends = m.plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient).filter_map(|p| match p.packet(){
            Some(Packet::RpcMessage(r)) if Some(r.entity) == own && names.get(r.name_id) == "sethostilelength" => {
                let d = f32::from_le_bytes(r.args.get(..4)?.try_into().ok()?);
                Some(m.unix(p.t) - g.origin() + f64::from(d))
            }
            _ => None,
        });
        if let Some(until) = ends.take_while(|u| u - HOSTILE_SECONDS < 0.0).last() {
            out.insert(m.plan.session.userid.to_string(), until);
        }
    }
    out
}

/// Per userid, each `RespawnAt`'s health in the window.
pub fn start_health(g: &Group) -> BTreeMap<String, Vec<Option<f32>>> {
    let mut out: BTreeMap<String, Vec<Option<f32>>> = BTreeMap::new();
    for m in &g.members {
        let hp = m.start_health.iter().map(|h| h.is_finite().then_some(*h));
        out.entry(m.plan.session.userid.to_string()).or_default().extend(hp);
    }
    out
}

/// Per userid, each `RespawnAt`'s `[calories, hydration]` in the window.
pub fn start_metabolism(g: &Group) -> BTreeMap<String, Vec<Option<[f32; 2]>>> {
    let mut out: BTreeMap<String, Vec<Option<[f32; 2]>>> = BTreeMap::new();
    for m in &g.members {
        out.entry(m.plan.session.userid.to_string()).or_default().extend(&m.start_metabolism);
    }
    out
}

/// Per userid, a pins'-clock time for `lastWoundedStartTime` when vanilla killed the player
/// outright before it was ever wounded or respawned in the window: only a wound within
/// `server.rewounddelay` before the window explains that (`EligibleForWounding`). The time sits
/// just inside the delay at the death, so every earlier hit in the window is refused too, as
/// vanilla's were.
pub fn wounded_before(g: &Group) -> BTreeMap<String, f64> {
    let mut users: BTreeMap<u64, Vec<&Member>> = BTreeMap::new();
    for m in &g.members {
        users.entry(m.plan.session.userid).or_default().push(m);
    }
    users
        .into_iter()
        .filter_map(|(u, ms)| Some((u.to_string(), killed_unwounded(g, &ms)? - REWOUND_DELAY + 0.5)))
        .filter(|(_, at)| *at <= 0.0)
        .collect()
}

/// Per userid, the pins'-clock time a wound the window's save holds ends (recovered or dead):
/// the first own snapshot of a member that drops the Wounded flag, when its first one in the
/// window had it (in game or a sleeper then). `WoundingTick`'s invoke and `woundedDuration` are
/// not saved. A wound a hit's death ended ([`hit_at`]) is left out: no `WoundingTick` concluded it.
pub fn saved_wounds(g: &Group, names: &Names) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    for m in &g.members {
        if !seen.insert(m.plan.session.userid) {
            continue;
        }
        let states = plan::own_states(&m.plan, m.life.finish_loading, m.life.end);
        let mut it = states.iter().map(|&(t, _, flags, life)| (t, flags & WOUNDED != 0 && life != DEAD, life == DEAD));
        if it.next().is_none_or(|(_, wounded, _)| !wounded) {
            continue;
        }
        if let Some((t, _, dead)) = it.find(|&(_, wounded, _)| !wounded)
            && !(dead && hit_at(g, names, m.plan.session.own_id, m.unix(t)))
        {
            out.entry(m.plan.session.userid.to_string()).or_insert(m.unix(t) - g.origin());
        }
    }
    out
}

/// Whether a client heard player `own` hit (`Client_SetJustAttacked`) in the frame of its snapshot at `unix`.
fn hit_at(g: &Group, names: &Names, own: Option<u64>, unix: f64) -> bool {
    g.members.iter().any(|m| {
        let near = |t: f64| (m.unix(t) - unix).abs() < SAME_FRAME;
        m.plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && near(p.t)).any(|p| {
            matches!(p.packet(), Some(Packet::RpcMessage(r)) if Some(r.entity) == own && names.get(r.name_id) == "client_setjustattacked")
        })
    })
}

/// Adds to `pins.saved_wounds` the users vanilla's probes show concluding a wound by
/// `WoundingTick` (its `CalculateRecoveryChance`) as their player's first wound end in the
/// window: a sleeper no member saw end it (hunt-15 s23: rsfbot2 died before it rejoined).
pub fn pin_probed(pins: &mut serde_json::Value, recs: &[Rec], origin: f64) {
    let users = player_users(recs);
    let mut first_end: BTreeMap<u64, f64> = BTreeMap::new();
    let mut concluded: BTreeMap<u64, Vec<f64>> = BTreeMap::new();
    for r in recs.iter().filter(|r| r.t >= origin) {
        let Some(ent) = r.ent else { continue };
        match r.f.as_str() {
            "BasePlayer.OnDied" | "BasePlayer.RecoverFromWounded" | "BasePlayer.StopWounded" => {
                first_end.entry(ent).and_modify(|t| *t = t.min(r.t)).or_insert(r.t);
            }
            "BasePlayer.CalculateRecoveryChance" if r.depth == 1 => concluded.entry(ent).or_default().push(r.t),
            _ => {}
        }
    }
    let Some(out) = pins["saved_wounds"].as_object_mut() else { return };
    for (ent, end) in first_end {
        let Some(user) = users.get(&ent) else { continue };
        let tick = concluded.get(&ent).into_iter().flatten().find(|&&t| t <= end && end - t < 0.05);
        if let Some(t) = tick {
            out.entry(user.to_string()).or_insert(serde_json::json!(t - origin));
        }
    }
}

/// Pins'-clock seconds of the user's first death in the window (over all its sessions), when no
/// snapshot before it showed it wounded or freshly respawned.
fn killed_unwounded(g: &Group, ms: &[&Member]) -> Option<f64> {
    let mut states: Vec<(f64, i32, i32)> = ms
        .iter()
        .flat_map(|m| {
            let s = plan::own_states(&m.plan, m.life.finish_loading, m.life.end);
            s.into_iter().map(move |(t, _, flags, life)| (m.unix(t) - g.origin(), flags, life))
        })
        .collect();
    states.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut alive = None;
    for (t, flags, life) in states {
        if flags & WOUNDED != 0 || (alive == Some(false) && life != DEAD && flags & SLEEPING != 0) {
            return None;
        }
        if life == DEAD && alive == Some(true) {
            return Some(t);
        }
        alive = Some(life != DEAD);
    }
    None
}
