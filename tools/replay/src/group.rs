//! Several client sessions of one capture replayed together (`--session all|<list>`, a marker
//! window): which connections take part, each one's cut of the window, and the one stream every
//! shared pin is read from. See docs/net/replay/SESSIONS.md § Several sessions.

use std::collections::HashSet;

use capdiff::names::Names;
use capdiff::session::{self, Select, Shared};
use rsf_net::tap::Record;
use rsf_net::{Direction, Packet};

use crate::plan::{self, Life, Plan};

/// `BasePlayer.PlayerFlags.Sleeping`.
const SLEEPING: i32 = 16;

/// One replayed connection.
pub struct Member {
    pub plan: Plan,
    /// Its cut of the window, session seconds: from its first FinishLoading in the window (or the
    /// window's start when it was in game before) to its last packet or the window's end.
    pub life: Life,
    /// Our side's connection id (and capture `conn`).
    pub guid: u64,
    /// In game when the window opened: restored from the save, its join compressed.
    pub preconnected: bool,
    /// Preconnected and awake then: woken as soon as the window opens.
    pub awake: bool,
    /// Session seconds of its disconnect inside the window.
    pub leaves: Option<f64>,
    /// The `Time.time` of the frame that read its own DisconnectReason (`leaves` is that frame's
    /// start): `Net.sv.Cycle` drops it before that frame's `BasePlayer.ServerCycle`, so its life
    /// story counts up to the frame before.
    pub leave_frame: Option<f32>,
    /// `leaves` is a kick vanilla's `BasePlayer.ServerCycle` made ([`server_cycle_kick`]).
    pub cycle_kick: bool,
    /// Each `RespawnAt` in the window, `[x, y, z, yaw]` (rsf.pins `spawns`).
    pub spawns: Vec<[f32; 4]>,
    /// Each one's health (rsf.pins `start_health`; NaN when the snapshot had none).
    pub start_health: Vec<f32>,
    /// Each one's `[calories, hydration]` (rsf.pins `start_metabolism`).
    pub start_metabolism: Vec<Option<[f32; 2]>>,
}

impl Member {
    /// Unix seconds of session time `t`.
    pub fn unix(&self, t: f64) -> f64 {
        self.plan.session.start + t
    }
}

pub struct Group {
    /// Ordered by their first FinishLoading (in the window), the lead first.
    pub members: Vec<Member>,
    /// Every line of the capture (`session::global`).
    pub merged: Plan,
    /// The window on `merged`'s clock: `finish_loading` is the pins' clock origin.
    pub span: Life,
    /// A marker window: replayed from its save, the pins' clock starts when it opens.
    pub windowed: bool,
}

impl Group {
    /// Unix seconds of the pins' clock origin.
    pub fn origin(&self) -> f64 {
        self.merged.session.start + self.span.finish_loading
    }

    /// Frees `merged`'s packets (only the pins read them; its `start` stays for [`Self::origin`]).
    pub fn drop_merged_packets(&mut self) {
        self.merged.session.packets = Vec::new();
    }
}

/// `all`, or a comma list of `first|last|#N|<conn>`.
pub fn conns(recs: &[Record], which: &str) -> Result<Vec<u64>, String> {
    let all: Vec<u64> = session::player_sessions(recs).into_iter().map(|s| s.0).collect();
    if which == "all" {
        return Ok(all);
    }
    let mut out = Vec::new();
    for part in which.split(',') {
        let c = match Select::parse(part.trim())? {
            Select::Index(i) => all.get(i).copied(),
            Select::Last => all.last().copied(),
            Select::Conn(c) => all.contains(&c).then_some(c),
        };
        out.push(c.ok_or_else(|| format!("no player session {part}; have {all:?}"))?);
    }
    Ok(out)
}

/// The members among `conns` in game inside `[start, end]` (unix; `None`: the capture's ends).
pub fn build(
    recs: &[Record],
    conns: &[u64],
    window: (Option<f64>, Option<f64>),
    saved: &HashSet<u64>,
    names: &Names,
) -> Result<Group, String> {
    let decoded = session::decode_all(recs);
    let merged = Plan { session: session::global(recs, &decoded, names), ready: 0.0, join: Vec::new(), lives: Vec::new() };
    let first = merged.session.start;
    let t0 = window.0.unwrap_or(f64::NEG_INFINITY);
    let t1 = window.1.unwrap_or_else(|| first + merged.session.packets.last().map_or(0.0, |p| p.t));
    let mut members = Vec::new();
    for &c in conns {
        // One unplannable session (a rejoin whose own snapshot never showed it asleep) must not
        // cost the window's other members their replay.
        let plan = match plan::build(session::select_shared(recs, &decoded, Select::Conn(c), names, Shared::All)?, names) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!("conn {c} left out of the replay: {e}");
                continue;
            }
        };
        if let Some(m) = member(plan, t0, t1) {
            members.push(m);
        }
    }
    members.sort_by(|a, b| a.unix(a.life.finish_loading).total_cmp(&b.unix(b.life.finish_loading)));
    // A rejoin into a sleeper — saved, or left by an earlier session — wakes it: no RespawnAt.
    let mut sleepers = saved.clone();
    for (i, m) in members.iter_mut().enumerate() {
        m.guid = i as u64 + 1;
        let own = m.plan.session.own_id;
        if !m.preconnected && !m.life.dead && own.is_some_and(|u| sleepers.contains(&u)) && !m.spawns.is_empty() {
            m.spawns.remove(0);
            m.start_health.remove(0);
            m.start_metabolism.remove(0);
        }
        sleepers.extend(own);
    }
    let origin = match (window.0, members.first()) {
        (Some(t), _) => t,
        (None, Some(lead)) => lead.unix(lead.life.finish_loading),
        (None, None) => return Err("no player session in game in the window".into()),
    };
    let span = Life {
        index: 0,
        spawn: [0.0; 3],
        yaw: 0.0,
        finish_loading: origin - first,
        end: t1 - first,
        end_reason: "window end",
        dead: false,
    };
    Ok(Group { members, merged, span, windowed: window.0.is_some() })
}

/// `plan`'s cut of `[t0, t1]` (unix), or `None` when it is never in game there.
fn member(plan: Plan, t0: f64, t1: f64) -> Option<Member> {
    let s = &plan.session;
    let (rel0, rel1) = (t0 - s.start, t1 - s.start);
    let last = s.packets.last().map_or(0.0, |p| p.t);
    if last < rel0 {
        return None;
    }
    let before: Vec<&Life> = plan.lives.iter().filter(|l| l.finish_loading < rel0).collect();
    let preconnected = !before.is_empty();
    let inside: Vec<&Life> = plan.lives.iter().filter(|l| l.finish_loading >= rel0 && l.finish_loading < rel1).collect();
    let first = if preconnected { before.last() } else { inside.first() }.copied()?.clone();
    let fl = if preconnected { rel0 } else { first.finish_loading };
    let spawns = inside.iter().filter(|l| !l.dead).map(|l| [l.spawn[0], l.spawn[1], l.spawn[2], l.yaw]).collect();
    let start_health = inside.iter().filter(|l| !l.dead).map(|l| plan::spawn_health(&plan, l).unwrap_or(f32::NAN)).collect();
    let start_metabolism = inside.iter().filter(|l| !l.dead).map(|l| plan::spawn_metabolism(&plan, l)).collect();
    // Gotcha: botfarm bots disconnect 0.1–1.5 s before `end-<n>`; staying on through the save
    // kept them Connected and counting life seconds vanilla's had stopped.
    let bye = s.packets.last().filter(|p| p.dir == Direction::ClientToServer && p.ty == "DisconnectReason");
    let leaves = (last < rel1).then_some(bye.and_then(|p| p.frame_t).unwrap_or(last));
    let leave_frame = bye.and_then(|p| p.frame_time).filter(|_| leaves.is_some());
    let kick = s.packets.last().filter(|p| p.dir == Direction::ServerToClient && p.ty == "DisconnectReason").and_then(|p| p.packet());
    let cycle_kick = leaves.is_some() && matches!(kick, Some(Packet::DisconnectReason(r)) if server_cycle_kick(&r.0));
    let life = Life {
        index: 1,
        finish_loading: fl,
        end: last.min(rel1),
        end_reason: if leaves.is_some() { "disconnect" } else { "window end" },
        ..first
    };
    let awake = preconnected && !asleep_at(&plan, rel0);
    Some(Member { plan, life, guid: 0, preconnected, awake, leaves, leave_frame, cycle_kick, spawns, start_health, start_metabolism })
}

/// Whether vanilla kicks for `reason` in `BasePlayer.ServerCycle`, after the frame's packets:
/// `ServerEnforceViolations`, `ServerKickIdlePlayers` and `ServerKickUnresponsivePlayers`. The
/// other reasons a player in game gets are given while its packet is handled, in `Net.sv.Cycle`.
fn server_cycle_kick(reason: &str) -> bool {
    reason.split_once(" Violation Level ").is_some_and(|(kind, _)| !kind.contains(' '))
        || (reason.starts_with("Idle for ") && reason.ends_with(" minutes"))
        || reason == "Unresponsive"
}

/// Whether the own player's last snapshot before `t` had it asleep.
fn asleep_at(plan: &Plan, t: f64) -> bool {
    let s = &plan.session;
    s.packets
        .iter()
        .take_while(|p| p.t < t)
        .filter(|p| p.dir == Direction::ServerToClient)
        .filter_map(|p| match p.packet(){
            Some(Packet::Entities(e)) => e.entity.base_player.as_ref().filter(|b| crate::plan::is_own(b, s.userid)),
            _ => None,
        })
        .last()
        .is_some_and(|b| b.player_flags & SLEEPING != 0)
}

#[cfg(test)]
#[path = "group_tests.rs"]
mod tests;
