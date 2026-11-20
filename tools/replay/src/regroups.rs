//! Vanilla's `GroupChange`s of a pinned animal or NPC (`animals.rs`, `npcs.rs`): a group switch
//! without a snapshot, sent to no viewer too. Ours replays it (rsf_server animal::puppet), and a
//! destroy in its frame is the viewers losing it, not a leave.

use serde::Serialize;

/// Seconds between a switch's `EntityDestroy`s and its `GroupChange` (one frame).
const SAME_FRAME: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Regroup {
    pub t: f64,
    pub group: u32,
}

/// Appends one switch; a send to several viewers is one.
pub fn push(v: &mut Vec<Regroup>, t: f64, group: u32) {
    let r = Regroup { t, group };
    if v.last() != Some(&r) {
        v.push(r);
    }
}

/// Whether a destroy at `t` belongs to a switch.
pub fn switched(v: &[Regroup], t: f64) -> bool {
    v.iter().any(|r| (r.t - t).abs() <= SAME_FRAME)
}
