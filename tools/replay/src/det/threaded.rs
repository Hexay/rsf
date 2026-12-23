//! The threaded snapshots' order rule (docs/net/REPLAY.md § Threaded snapshot order): inside one
//! `BasePlayer.SendEntitySnapshots` call, recognised from vanilla's capture alone, thread-pool sends may
//! interleave with the main thread's and across batches. The streams are judged by `join_span::judge`.

use std::collections::{HashMap, HashSet};

use rsf_net::{Packet, UNORDERED};

use super::join_span::{self, Fault};
use super::sends::Msg;

/// `Server.SnapshotTaskBatchCount`: `MergeDepsChains` closes a batch once it holds more sends than this.
const TASK_BATCH: usize = 64;
/// `Server.updatebatch`: a longer flush may have left a queued entity for a later one.
const UPDATE_BATCH: usize = 512;
/// `BasePlayer.IsBot`: ids below it never take part in occlusion.
const FIRST_HUMAN_ID: u64 = 10_000_000;

/// What a vanilla send says about the flush, from its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    GroupEnter(u32),
    Snapshot(Snap),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snap {
    pub group: u32,
    pub parent: Option<u64>,
    /// Entity counter 0xffffffff: `SendAsSnapshot(ordered: false)`, a thread-pool send.
    pub unordered: bool,
    /// An ordered send the flush must have made ([`mark_queued`]).
    pub queued: bool,
    /// A human player: `OcclusionSendUpdates` sends those unordered too.
    pub human: bool,
}

pub fn seen(p: &Packet) -> Option<Seen> {
    match p {
        Packet::GroupEnter(g) => Some(Seen::GroupEnter(g.0)),
        Packet::Entities(e) => Some(Seen::Snapshot(Snap {
            group: e.entity.base_networkable.as_ref()?.group,
            parent: e.entity.parent.as_ref().map(|p| p.uid.0).filter(|&id| id != 0),
            unordered: e.num == UNORDERED,
            queued: false,
            human: e.entity.base_player.as_ref().is_some_and(|b| b.userid >= FIRST_HUMAN_ID),
        })),
        _ => None,
    }
}

fn snap(m: &Msg) -> Option<&Snap> {
    match &m.seen {
        Some(Seen::Snapshot(s)) => Some(s),
        _ => None,
    }
}

/// Marks the ordered snapshots that came from the connection's SnapshotQueue, which only the flush sends:
/// the entity's group was entered earlier in the same frame, the entity is older than the frame (a spawn
/// sends itself at once) and was sent once in it. `spawned`: (frame, id) of vanilla's spawns.
pub fn mark_queued(conn: &mut [Msg], spawned: &HashSet<(i64, u64)>) {
    for frame in conn.chunk_by_mut(|x, y| x.f == y.f) {
        let mut sent: HashMap<Option<u64>, usize> = HashMap::new();
        for m in frame.iter().filter(|m| snap(m).is_some()) {
            *sent.entry(m.ent).or_default() += 1;
        }
        let mut entered = HashSet::new();
        for m in frame {
            let once = sent.get(&m.ent) == Some(&1) && m.ent.is_some_and(|e| !spawned.contains(&(m.f, e)));
            match &mut m.seen {
                Some(Seen::GroupEnter(g)) => {
                    entered.insert(*g);
                }
                Some(Seen::Snapshot(s)) => s.queued = once && !s.unordered && entered.contains(&s.group),
                None => {}
            }
        }
    }
}

/// Unordered snapshots per frame over every connection: a flush's batches span its connections.
pub fn per_frame(conns: &[Vec<Msg>]) -> HashMap<i64, usize> {
    let mut n = HashMap::new();
    for m in conns.iter().flatten().filter(|m| snap(m).is_some_and(|s| s.unordered)) {
        *n.entry(m.f).or_default() += 1;
    }
    n
}

/// The flush in vanilla's sends `a` that holds index `i`: a run of one frame's snapshots, cut to the first
/// and last one known to be the flush's (unordered or queued). An ordered one outside those may precede or
/// follow the call, so it stays exact. `None`: no threaded send there, or occlusion may have sent the run.
pub fn span(a: &[Msg], i: usize) -> Option<(usize, usize)> {
    let f = a.get(i)?.f;
    let here = |m: &&Msg| m.f == f && snap(m).is_some();
    let lo = i - a[..i].iter().rev().take_while(here).count();
    let run = &a[lo..i + a[i..].iter().take_while(here).count()];
    let threaded = |m: &Msg| snap(m).is_some_and(|s| s.unordered);
    if !run.iter().any(threaded) || run.iter().any(|m| threaded(m) && snap(m).is_some_and(|s| s.human)) {
        return None;
    }
    let whole = run.len() <= UPDATE_BATCH;
    let flushed = |m: &Msg| threaded(m) || (whole && snap(m).is_some_and(|s| s.queued));
    let (from, to) = (lo + run.iter().position(flushed)?, lo + run.iter().rposition(flushed)? + 1);
    (from..to).contains(&i).then_some((from, to))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Broken {
    Stream(Fault),
    /// More threaded sends in mutually reversed order than there were batches to reorder.
    Batches { reversed: usize, batches: usize },
}

/// Vanilla's flush `a` against ours' same positions `b`. What stays fixed: the main thread's sends, each
/// entity's, each parent chain's, and the order within a batch, of which `unordered` (the frame's threaded
/// sends, all connections) make at most one per `TASK_BATCH` + 1.
pub fn judge(a: &[Msg], b: &[Msg], unordered: usize) -> Result<usize, Broken> {
    join_span::judge(a, b, |m| m.ent).map_err(Broken::Stream)?;
    let keys = chains(a);
    let excused = join_span::judge(a, b, |m| keys.get(m.h.as_str()).copied().unwrap_or(m.ent)).map_err(Broken::Stream)?;
    let at: HashMap<&str, usize> = a.iter().enumerate().filter(|(_, m)| snap(m).is_some_and(|s| s.unordered)).map(|(i, m)| (m.h.as_str(), i)).collect();
    let reversed = longest_reversed(b.iter().filter_map(|m| at.get(m.h.as_str()).copied()));
    let batches = unordered.div_ceil(TASK_BATCH + 1);
    if reversed > batches { Err(Broken::Batches { reversed, batches }) } else { Ok(excused) }
}

/// Each send's stream, by its hash: the main thread's is `None`, a threaded one's is the topmost parent
/// among the flush's threaded sends (`BuildSnapshotDependencyChains` keeps such a chain in one batch).
fn chains(a: &[Msg]) -> HashMap<&str, Option<u64>> {
    let parents: HashMap<u64, Option<u64>> = a.iter().filter_map(|m| Some((m.ent?, snap(m).filter(|s| s.unordered)?.parent))).collect();
    let root = |mut e: u64| {
        for _ in 0..parents.len() {
            match parents.get(&e).copied().flatten().filter(|p| parents.contains_key(p)) {
                Some(p) => e = p,
                None => break,
            }
        }
        e
    };
    a.iter().map(|m| (m.h.as_str(), m.ent.filter(|e| parents.contains_key(e)).map(root))).collect()
}

/// The longest decreasing subsequence: k sequences merged in two ways never reverse more than k items pairwise.
fn longest_reversed(s: impl Iterator<Item = usize>) -> usize {
    let mut tails: Vec<std::cmp::Reverse<usize>> = Vec::new();
    for x in s.map(std::cmp::Reverse) {
        match tails.partition_point(|t| *t < x) {
            n if n == tails.len() => tails.push(x),
            n => tails[n] = x,
        }
    }
    tails.len()
}

#[cfg(test)]
#[path = "threaded_tests.rs"]
mod tests;
