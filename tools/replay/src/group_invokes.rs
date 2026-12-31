//! rsf.pins `group_invokes_by_user`: a player's `UpdateNetworkGroup` invoke vanilla had pending
//! when the player joined the window (rsf_server::entity::network::seed_group_update). Vanilla
//! schedules it 5 s after a position tick that saw the transform change
//! (`TryScheduleUpdateNetworkGroup`) and a window's save keeps no invokes, so ours starts it at
//! the first move. The player's first own GroupChange less than 5 s after its join (Ready) can
//! only come from one scheduled before it (`Time.time` lag only delays an invoke). Gotcha: an
//! invoke that fires without moving the player sends nothing and stays unseen.
//! itemphys-poses-s40: 37667 and 45529 switch at +4.52 s, ours' first moves +0.41 / +2.89 s.

use std::collections::{BTreeMap, HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};

use crate::group::{Group, Member};
use crate::probes::Rec;

/// `BaseEntity.TryScheduleUpdateNetworkGroup`'s delay (s).
const DELAY: f64 = 5.0;

/// An RPC after which a GroupChange can be a direct `UpdateNetworkGroup`: a respawn's
/// StartLoading, a mount/dismount's `SetParent`.
fn direct(rpc: &str) -> bool {
    rpc == "startloading" || rpc.contains("mount")
}

/// Per userid, each session's `[join, run]` on the pins' clock, in join order: the join, and the
/// pending invoke's run ([`loading_switch`], else its first own GroupChange after FinishLoading
/// with no direct `UpdateNetworkGroup` cause before it: a respawn or teleport command, [`direct`] RPCs).
/// siege-wire-s4: a dead joiner's `respawn`. vehicles3-deepsea user 0: session 1's run at +1.15
/// (after a `teleportpos`), session 5's at 81.81; one entry per user kept only the last.
pub fn by_user(g: &Group, names: &Names) -> BTreeMap<String, Vec<[f64; 2]>> {
    let o = g.origin();
    let mut out: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    let mut seen = HashSet::new();
    for m in &g.members {
        let s = &m.plan.session;
        let Some(own) = s.own_id else { continue };
        let joined = if m.preconnected { o } else { m.unix(m.plan.ready) };
        let after: Vec<_> = s.packets.iter().filter(|p| p.t > m.life.finish_loading).collect();
        let change = after
            .iter()
            .enumerate()
            .map_while(|(i, p)| match p.packet(){
                Some(Packet::RpcMessage(r)) if direct(&names.get(r.name_id)) => None,
                Some(Packet::ConsoleCommandC2S(c)) if ["respawn", "teleport"].iter().any(|k| c.0.trim_start().starts_with(k)) => None,
                Some(Packet::GroupChange(c)) if p.dir == Direction::ServerToClient && c.id == own => Some(Some(i)),
                _ => Some(None),
            })
            .flatten()
            .next();
        let from = if seen.insert(s.userid) { o } else { joined };
        let first = loading_switch(g, m, own, from).or_else(|| change.map(|i| m.unix(switch_start(&after[..=i]))));
        if let Some(t) = first.filter(|&t| t - if t < joined { o } else { joined } < DELAY) {
            out.entry(s.userid.to_string()).or_default().push([joined - o, t - o]);
        }
    }
    for v in out.values_mut() {
        v.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    out
}

/// Adds to `group_invokes_by_user` the run no GroupChange shows ([`sleeper_run`]), for a user whose first session has none.
/// gather8-siege-s7 user 1: it kept the teleport at +1.3 s from scheduling, so the turn at +3.6 s did (switch +8.6 s, ours +6.3 s).
pub fn pin_probed(pins: &mut serde_json::Value, recs: &[Rec], g: &Group) {
    let o = g.origin();
    let mut seen = HashSet::new();
    for m in g.members.iter().filter(|m| seen.insert(m.plan.session.userid) && !m.preconnected) {
        let s = &m.plan.session;
        let Some(run) = s.own_id.and_then(|own| sleeper_run(recs, own, o)) else { continue };
        let join = m.unix(m.plan.ready) - o;
        let runs = &mut pins["group_invokes_by_user"][s.userid.to_string()];
        let mut all: Vec<[f64; 2]> = serde_json::from_value(runs.clone()).unwrap_or_default();
        if all.first().is_none_or(|r| r[0] > join) {
            all.insert(0, [join, run - o]);
            *runs = serde_json::json!(all);
        }
    }
}

/// The run (unix s) still pending at `origin` of a sleeper's invoke: `BasePlayer.MovePosition` (`ServerFall`) schedules it.
/// Gotcha: an awake player's position ticks schedule unprobed, so a player seen ticking before has no known run.
fn sleeper_run(recs: &[Rec], own: u64, origin: f64) -> Option<f64> {
    let before = || recs.iter().filter(|r| r.ent == Some(own) && r.t < origin);
    let mut run = None;
    for r in before().filter(|r| r.f == "BasePlayer.MovePosition") {
        if run.is_none_or(|due| r.t >= due) {
            run = Some(r.t + DELAY);
        }
    }
    let awake = before().any(|r| r.f == "BasePlayer.OnReceiveTick" && r.t >= origin - 2.0 * DELAY);
    run.filter(|&due| due > origin && !awake)
}

/// A woken sleeper's invoke run between `from` (the window's start for a user's first session,
/// else its join) and FinishLoading (unix s): its session isn't subscribed yet, so only the
/// capture's GroupChange to the new group's viewers shows it. parent-balloon user 2: saved in a
/// stale group, vanilla switched offline at +2.95 s (joined +6.85), ours kept it and subscribed
/// round the stale cell. A run before the join is seeded at boot (rsf_server::entity::group_pins::seed).
fn loading_switch(g: &Group, m: &Member, own: u64, from: f64) -> Option<f64> {
    if crate::plan::new_player_point(&m.plan).is_some() {
        return None;
    }
    let s = &g.merged.session;
    let loaded = m.unix(m.life.finish_loading);
    s.packets
        .iter()
        .filter(|p| p.dir == Direction::ServerToClient && s.start + p.t > from && s.start + p.t < loaded)
        .find(|p| matches!(p.packet(), Some(Packet::GroupChange(c)) if c.id == own))
        .map(|p| s.start + p.t)
}

/// A direct cause this long before a switch makes it the cause's, not the invoke's.
const DIRECT_WINDOW: f64 = 0.1;

/// rsf.pins `group_switches_by_user`: per userid, the pins'-clock start of each own GroupChange
/// with no direct cause ([`direct`] RPC, respawn or teleport command) in the [`DIRECT_WINDOW`]
/// before it: an `UpdateNetworkGroup` invoke's run, whose frame is vanilla's frame timing
/// (rsf_server::entity::group_pins). Captures with ClockTap `frames` don't pin it (multi.rs).
pub fn switches_by_user(g: &Group, names: &Names) -> BTreeMap<String, Vec<f64>> {
    let o = g.origin();
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for m in &g.members {
        let s = &m.plan.session;
        let Some(own) = s.own_id else { continue };
        let mut held = HashMap::new();
        s.packets.iter().take_while(|p| p.t <= m.life.finish_loading).for_each(|p| hold(&mut held, p));
        let after: Vec<_> = s.packets.iter().filter(|p| p.t > m.life.finish_loading && p.t <= m.life.end).collect();
        let mut cause = f64::NEG_INFINITY;
        for (i, p) in after.iter().enumerate() {
            match p.packet(){
                Some(Packet::RpcMessage(r)) if direct(&names.get(r.name_id)) => cause = p.t,
                Some(Packet::ConsoleCommandC2S(c)) if ["respawn", "teleport"].iter().any(|k| c.0.trim_start().starts_with(k)) => cause = p.t,
                Some(Packet::GroupChange(c)) if p.dir == Direction::ServerToClient && c.id == own && p.t - cause > DIRECT_WINDOW => {
                    let start = switch_start(&after[..=i]);
                    let lead = if update_follows(&after[i + 1..], start, &entered(&after[..i]), &held) { FRAME } else { 0.0 };
                    out.entry(s.userid.to_string()).or_default().push(m.unix(start) - o - lead);
                }
                _ => {}
            }
            hold(&mut held, p);
        }
    }
    for v in out.values_mut() {
        v.sort_by(f64::total_cmp);
    }
    out
}

/// Ours' frame (the lockstep grid).
const FRAME: f64 = 1.0 / 240.0;

/// The switch's drain this soon means "the next vanilla frame": above one frame (3–8 ms seen),
/// far below the 0.125 s update interval. A frame-gap stand-in, since pinned captures have no
/// ClockTap frames (multi.rs drops the pin when they do).
const UPDATE_FOLLOWS: f64 = 0.02;

/// Whether vanilla's player update came the frame after the switch. Vanilla's order matches ours
/// (ServerMgr.Update → BasePlayer.ServerCycle, then InvokeHandlerBase.LateUpdate), so the invoke
/// ran in the frame before; the send stamp maps it into ours' update frame, after that update,
/// draining one update late (netvis-reconnect user 2 21.465 → 21.469; spawns-unsaved-s4 user 2
/// 14.447 → 14.455). Pinned a frame early then. The drain is the first snapshot of an entity the
/// conn didn't hold, in a group the switch entered (SendEntityUpdates, only at the update). A
/// player and its children don't count: they come from `ServerUpdateOcclusionParallel`'s found
/// pairs, every frame. siege-wire-s3: user 1's 3 at +15 ms (another group) and 16 switches'
/// occlusion player + children at +1–5 ms (drains +42–111 ms) counted as drains cost 31 → 42.
fn update_follows(rest: &[&capdiff::session::Pkt], start: f64, entered: &[u32], held: &HashMap<u64, u32>) -> bool {
    let mut players = Vec::new();
    rest.iter().filter(|p| p.dir == Direction::ServerToClient).take_while(|p| p.t - start < UPDATE_FOLLOWS).any(|p| {
        let Some(Packet::Entities(e)) = p.packet()else { return false };
        let Some(n) = &e.entity.base_networkable else { return false };
        if e.entity.base_player.is_some() {
            players.push(n.uid.0);
            return false;
        }
        let child = e.entity.parent.as_deref().is_some_and(|q| players.contains(&q.uid.0));
        !child && entered.contains(&n.group) && !held.contains_key(&n.uid.0)
    })
}

/// The conn's client-side entities (uid → group): snapshots add, destroys and group leaves drop.
fn hold(held: &mut HashMap<u64, u32>, p: &capdiff::session::Pkt) {
    if p.dir != Direction::ServerToClient {
        return;
    }
    match p.packet(){
        Some(Packet::Entities(e)) => {
            if let Some(n) = &e.entity.base_networkable {
                held.insert(n.uid.0, n.group);
            }
        }
        Some(Packet::EntityDestroy(d)) => {
            held.remove(&d.id);
        }
        Some(Packet::GroupLeave(g)) => held.retain(|_, grp| *grp != g.0),
        _ => {}
    }
}

/// The groups the switch's high-priority enters (just before its GroupChange) subscribed.
fn entered(before: &[&capdiff::session::Pkt]) -> Vec<u32> {
    before
        .iter()
        .rev()
        .map_while(|p| match p.packet(){
            Some(Packet::GroupEnter(g)) if p.dir == Direction::ServerToClient => Some(g.0),
            _ => None,
        })
        .collect()
}

/// The switch's first send: `OnSubscriptionChange`'s high-priority GroupEnters go out before the
/// GroupChange (`SwitchGroup`). proj2-pitchsetter user 1: enters +0.8268 s, GroupChange +0.8286 s,
/// so pinning the GroupChange ran ours' switch a frame late, after that frame's subscription update.
fn switch_start(upto: &[&capdiff::session::Pkt]) -> f64 {
    let (last, before) = upto.split_last().map_or((0.0, &[][..]), |(l, b)| (l.t, b));
    before
        .iter()
        .rev()
        .take_while(|p| p.dir == Direction::ServerToClient && matches!(p.packet(), Some(Packet::GroupEnter(_))))
        .last()
        .map_or(last, |p| p.t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recs(calls: &[(f64, &str)]) -> Vec<Rec> {
        calls.iter().filter_map(|(t, f)| serde_json::from_value(serde_json::json!({"t": t, "seq": 1, "fn": f, "ent": 7})).ok()).collect()
    }

    #[test]
    fn a_fallen_sleepers_invoke_is_still_pending() {
        let fall = "BasePlayer.MovePosition";
        assert_eq!(sleeper_run(&recs(&[(96.0, fall), (99.5, fall)]), 7, 100.0), Some(101.0), "the second move found one pending");
        assert_eq!(sleeper_run(&recs(&[(94.0, fall), (99.5, fall)]), 7, 100.0), Some(104.5), "the first had run");
        assert_eq!(sleeper_run(&recs(&[(94.0, fall), (100.5, fall)]), 7, 100.0), None, "run before the window, or in it");
        assert_eq!(sleeper_run(&recs(&[(96.0, fall)]), 8, 100.0), None, "another player's");
        assert_eq!(sleeper_run(&recs(&[(95.0, "BasePlayer.OnReceiveTick"), (99.5, fall)]), 7, 100.0), None, "awake before");
    }
}
