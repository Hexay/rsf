//! Vanilla's player-type NPCs in a life (scarecrows, scientists, tunnel dwellers …), for the
//! server's `rsf.pins` `npcs` (rsf_server::npc::pins): each one's snapshot and children as vanilla
//! sent them, its poses, its later snapshots and the RPCs its AI made it send (`Signal.Attack`
//! swings). The AI is not run; saved NPCs (shopkeepers) come from the `.sav`.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use rsf_proto::Message;
use rsf_proto::generated::protobuf::Entity;
use serde::Serialize;

use crate::animals::{Rpc, Step};
use crate::regroups::{self, Regroup};
use crate::plan::{Life, Plan};

#[cfg(test)]
#[path = "npcs_tests.rs"]
mod tests;

#[derive(Debug, Clone, Serialize)]
pub struct Snap {
    pub t: f64,
    /// Hex `ProtoBuf.Entity`.
    pub snapshot: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Npc {
    pub uid: u64,
    pub prefab: u32,
    /// The parent's uid for a child (its held entities); 0 for an NPC.
    #[serde(skip_serializing_if = "is_zero")]
    pub parent: u64,
    /// Its first snapshot vanilla sent, hex.
    pub snapshot: String,
    pub start: Option<Step>,
    pub track: Vec<Step>,
    pub leaves: Vec<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub regroups: Vec<Regroup>,
    pub rpcs: Vec<Rpc>,
    /// Later snapshots whose state (not pose) changed.
    pub snaps: Vec<Snap>,
    /// A child's first vanilla send, when in a later send frame than its parent's (taps with sf/stt
    /// only): limited till then (limitNetworking until `PlayerInventory.UpdatedVisibleHolsteredItems`).
    /// limitNetworking is one flag for every connection, so the first send on any connection ends it;
    /// a conn's own later first send is its join/queue timing, not the flag (clocks5-hunt-s3-tt 29155).
    /// TODO(exact): a tap without sf/stt (each child's and parent's first-send frame) keeps it shown with its parent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<f64>,
    /// That send's frame (`Time.time`): the show lands before that frame's flushes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_tt: Option<f32>,
    /// Its group slot vs its parent's, from each time on (the first from the start): ahead where vanilla
    /// sent it unordered in the parent's join frame (parent ordered), so gathered first; behind where it
    /// rode the parent's chain. A change lands just after the previous join. Vanilla's order comes from
    /// `ListHashSet.Remove` moving the last member into a leaver's slot, a history replays don't carry.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ahead: Vec<(f64, bool)>,
}

pub const ROOTS: [&str; 2] = ["assets/prefabs/npc/", "assets/rust.ai/agents/npcplayer/"];
/// How long after the life's end the replay still collects responses (`fast.rs` / `drive.rs`).
const RESPONSE_TAIL: f64 = 3.0;
/// A destroy this soon before the NPC's next snapshot is a group switch (the viewers losing it),
/// which the snapshot's group reproduces; it is not hidden.
const SWITCH: f64 = 0.5;
/// Slack (s) after a destroy before what other viewers still hear of the NPC counts.
const VIEWER_LEAVE: f64 = 0.05;
/// What the server sends itself: its damage path's `SetJustAttacked`.
const OURS: [&str; 1] = ["client_setjustattacked"];
/// `Signal.Flinch_Head` ..= `Flinch_RearTorso`: `BasePlayer.OnAttacked`'s, ours too.
const FLINCHES: std::ops::RangeInclusive<i32> = 5..=9;
/// Records of one per-subscriber loop lie µs apart; a frame is ≥ 1 ms.
const SAME_LOOP: f64 = 0.001;

/// The last single-recipient RPC pinned per NPC: (t, name, args, recipients so far).
type Echoes = HashMap<u64, (f64, u32, Vec<u8>, HashSet<u64>)>;

/// Whether a single-recipient RPC record repeats the previous one to another subscriber.
/// Vanilla's per-subscriber sends (`PlayerInventory.SendUpdatedInventoryInternal`'s
/// EveryoneButLocal: one `RpcTarget.Player` per group subscriber) are logged once per recipient,
/// while the puppet re-sends each pinned RPC to the whole group (`rpc_to_group`), so only the
/// loop's first record is pinned.
fn echo(last: &mut Echoes, entity: u64, t: f64, conn: u64, name: u32, args: &[u8]) -> bool {
    if let Some(l) = last.get_mut(&entity)
        && t - l.0 < SAME_LOOP
        && l.1 == name
        && l.2 == args
        && l.3.insert(conn)
    {
        return true;
    }
    last.insert(entity, (t, name, args.to_vec(), HashSet::from([conn])));
    false
}

fn is_flinch(name: &str, args: &[u8]) -> bool {
    name == "signalfromserverex" && args.get(..4).is_some_and(|b| FLINCHES.contains(&i32::from_le_bytes([b[0], b[1], b[2], b[3]])))
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

fn is_npc(path: &str, e: &Entity) -> bool {
    e.base_player.is_some() && ROOTS.iter().any(|r| path.starts_with(r)) && !path.contains("corpse")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// The snapshot's state without what moves every frame (pose, time, group).
fn state(e: &Entity) -> Vec<u8> {
    let mut e = e.clone();
    if let Some(b) = e.base_entity.as_mut() {
        b.pos = Default::default();
        b.rot = Default::default();
        b.time = 0.0;
    }
    if let Some(n) = e.base_networkable.as_mut() {
        n.group = 0;
    }
    e.created_this_frame = false;
    e.to_bytes().unwrap_or_default()
}

pub fn npcs(plan: &Plan, life: &Life, saved: &HashSet<u64>, names: &Names) -> Vec<Npc> {
    let t0 = life.finish_loading;
    let in_life = |t: f64| t > t0 && t <= life.end + RESPONSE_TAIL;
    let mut out: HashMap<u64, Npc> = HashMap::new();
    let mut last_state: HashMap<u64, Vec<u8>> = HashMap::new();
    let mut destroys: HashMap<u64, Vec<f64>> = HashMap::new();
    // Poses/RPCs any viewer still got: a destroy before one is that viewer's leave, not a hide.
    let mut heard: HashMap<u64, Vec<f64>> = HashMap::new();
    // Each one's first send on any connection: (time, send frame `Time.time`).
    let mut first_sent: HashMap<u64, (f64, Option<f32>)> = HashMap::new();
    // Each one's first send per connection: (time, send frame `Time.time`, unordered).
    let mut joined: HashMap<(u64, u64), (f64, Option<f32>, bool)> = HashMap::new();
    let mut echoes = Echoes::new();
    let users = capdiff::session::users(&plan.session.packets);
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        if p.t > life.end + RESPONSE_TAIL {
            break;
        }
        match p.packet(){
            Some(Packet::Entities(msg)) => {
                let e = &msg.entity;
                let (Some(n), Some(_)) = (&e.base_networkable, e.base_entity.as_deref()) else { continue };
                let uid = n.uid.0;
                if saved.contains(&uid) {
                    continue;
                }
                // Before the filter: a frame's tap can list a child ahead of its parent (siege-s7 28970).
                first_sent.entry(uid).or_insert((p.t, p.send_time));
                joined.entry((uid, p.conn)).or_insert((p.t, p.send_time, msg.num == u32::MAX));
                let parent = e.parent.as_deref().map_or(0, |p| p.uid.0);
                let root = is_npc(&names.get(n.prefab_id), e);
                // Any depth: a held gun's mods (flashlight, lasersight) hang off the gun.
                if !out.contains_key(&uid) && !root && !(parent != 0 && out.contains_key(&parent)) {
                    continue;
                }
                let s = state(e);
                let a = out.entry(uid).or_insert_with(|| Npc { uid, prefab: n.prefab_id, parent, snapshot: hex(&e.to_bytes().unwrap_or_default()), ..Default::default() });
                let changed = last_state.get(&uid).is_some_and(|l| *l != s);
                last_state.insert(uid, s);
                if parent != 0 {
                    if in_life(p.t) && changed {
                        a.snaps.push(Snap { t: p.t - t0, snapshot: hex(&e.to_bytes().unwrap_or_default()) });
                    }
                    continue;
                }
                let Some(step) = Step::snapshot(p.t - t0, msg, p, &users) else { continue };
                if p.t <= t0 {
                    a.start = Some(step);
                    a.snapshot = hex(&e.to_bytes().unwrap_or_default());
                } else if in_life(p.t) {
                    a.track.push(step);
                    if changed {
                        a.snaps.push(Snap { t: p.t - t0, snapshot: hex(&e.to_bytes().unwrap_or_default()) });
                    }
                }
            }
            Some(Packet::EntityPosition(e)) => {
                if let Some(a) = out.get_mut(&e.id).filter(|a| a.parent == 0 && in_life(p.t)) {
                    heard.entry(e.id).or_default().push(p.t);
                    let (q, r) = (&e.position, &e.rotation);
                    a.track.push(Step::position(p.t - t0, [q.x, q.y, q.z], [r.x, r.y, r.z]));
                }
            }
            Some(Packet::EntityDestroy(d)) if out.get(&d.id).is_some_and(|a| a.parent == 0) => {
                destroys.entry(d.id).or_default().push(p.t);
            }
            Some(Packet::GroupChange(g)) if in_life(p.t) => {
                if let Some(a) = out.get_mut(&g.id).filter(|a| a.parent == 0) {
                    regroups::push(&mut a.regroups, p.t - t0, g.group);
                }
            }
            // An NPC's owner RPCs (`SetHostileLength`, `UpdateMetabolism` …) reach no one.
            Some(Packet::RpcMessage(r)) if !p.unheard => {
                let name = names.get(r.name_id);
                if OURS.contains(&name.as_str()) || is_flinch(&name, &r.args) || !in_life(p.t) {
                    continue;
                }
                if let Some(a) = out.get_mut(&r.entity) {
                    if a.parent == 0 {
                        heard.entry(r.entity).or_default().push(p.t);
                    }
                    if !p.shared && echo(&mut echoes, r.entity, p.t, p.conn, r.name_id, &r.args) {
                        continue;
                    }
                    a.rpcs.push(Rpc { t: p.t - t0, name: r.name_id, args: hex(&r.args), tt: p.send_time });
                }
            }
            _ => {}
        }
    }
    let mut npcs: Vec<Npc> = out.into_values().collect();
    for a in &mut npcs {
        let seen: Vec<f64> = a.track.iter().filter(|s| s.group.is_some()).map(|s| s.t + t0).collect();
        for &t in destroys.get(&a.uid).into_iter().flatten() {
            if t <= t0 {
                // Gone from every view at the start: it waits hidden for its next snapshot.
                if a.start.is_some_and(|s| s.t + t0 < t) {
                    a.start = None;
                }
                continue;
            }
            let regrouped = regroups::switched(&a.regroups, t - t0) || seen.iter().any(|&s| s >= t && s - t <= SWITCH);
            let next_seen = seen.iter().copied().filter(|&s| s > t).fold(f64::INFINITY, f64::min);
            let still_heard = heard.get(&a.uid).is_some_and(|h| h.iter().any(|&h| h > t + VIEWER_LEAVE && h < next_seen));
            if in_life(t) && !regrouped && !still_heard {
                a.leaves.push(t - t0);
            }
        }
    }
    for a in npcs.iter_mut().filter(|a| a.parent != 0) {
        let (Some(&(t, tt)), Some(&(_, ptt))) = (first_sent.get(&a.uid), first_sent.get(&a.parent)) else { continue };
        // Gotcha: by send frame only; the tap orders one frame's child and parent either way.
        let later = matches!((tt, ptt), (Some(f), Some(pf)) if f > pf);
        a.ahead = slot_order(&joined, a.uid, a.parent, t0);
        if later && in_life(t) {
            a.first = Some(t - t0);
            a.first_tt = tt;
        }
    }
    let parents: HashMap<u64, u64> = npcs.iter().map(|a| (a.uid, a.parent)).collect();
    let depth = |mut uid: u64| {
        let mut d = 0;
        while let Some(&p) = parents.get(&uid).filter(|&&p| p != 0 && d < 16) {
            (uid, d) = (p, d + 1);
        }
        d
    };
    npcs.sort_by_cached_key(|a| (depth(a.uid), a.uid));
    npcs
}

/// [`Npc::ahead`]: per connection both sent in one join frame, the parent ordered; empty unless ever ahead.
fn slot_order(joined: &HashMap<(u64, u64), (f64, Option<f32>, bool)>, child: u64, parent: u64, t0: f64) -> Vec<(f64, bool)> {
    let mut seen: Vec<(f64, bool)> = joined
        .iter()
        .filter(|((uid, _), _)| *uid == child)
        .filter_map(|(&(_, conn), &(_, f, unordered))| {
            let &(pt, pf, p_unordered) = joined.get(&(parent, conn))?;
            (f.is_some() && f == pf && !p_unordered).then_some((pt, unordered))
        })
        .collect();
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    if !seen.iter().any(|s| s.1) {
        return Vec::new();
    }
    let mut out = vec![(seen[0].0 - t0, seen[0].1)];
    for w in seen.windows(2).filter(|w| w[1].1 != w[0].1) {
        out.push((w[0].0 - t0 + 0.001, w[1].1));
    }
    out
}
