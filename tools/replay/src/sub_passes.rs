//! When vanilla's limited `UpdateSubscriptions` passes ran for one connection (rsf_server
//! entity::network, `rsf.pins` `subscription_passes_by_user`): one per frame of `GroupEnter` /
//! `GroupLeave` sends. The gate compares a mid-frame `realtimeSinceStartup` read with the last
//! pass + `entitybatchtime`, so on the 8 Hz grid the next pass is a tie at 8 updates (1.000 s)
//! that realtime jitter breaks (8 or 9, about evenly); the capture does not record it. A pass
//! with nothing to send leaves no trace.
//! TODO: prefer ClockTap's `subs` records (every gate pass, since fix-clocktap2) when a capture has them.

use std::collections::BTreeMap;

use rsf_net::{Direction, Packet};

use crate::group::Group;
use crate::plan::{Life, Plan};

/// Sends this close together are one frame's.
const FRAME: f64 = 0.004;

/// `subscription_passes_by_user` of one replayed life, on the life's clock (FinishLoading = 0).
pub fn by_user_of_life(plan: &Plan, life: &Life) -> BTreeMap<String, Vec<f64>> {
    let t = passes(plan, life.finish_loading, life.end, -life.finish_loading);
    (!t.is_empty()).then(|| (plan.session.userid.to_string(), t)).into_iter().collect()
}

/// `subscription_passes_by_user` of a group, on the pins' clock, a user's sessions in order.
pub fn by_user_of_group(g: &Group) -> BTreeMap<String, Vec<f64>> {
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for m in &g.members {
        let shift = m.unix(0.0) - g.origin();
        out.entry(m.plan.session.userid.to_string()).or_default().extend(passes(&m.plan, m.life.finish_loading, m.life.end, shift));
    }
    out.retain(|_, t| !t.is_empty());
    for t in out.values_mut() {
        t.sort_by(f64::total_cmp);
    }
    out
}

/// Frames of `GroupEnter`/`GroupLeave` sends between session seconds `from` and `to`, on a clock
/// where session time `t` reads `t + shift`.
fn passes(plan: &Plan, from: f64, to: f64, shift: f64) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.t >= from && p.t <= to && p.dir == Direction::ServerToClient) {
        if !matches!(p.packet, Some(Packet::GroupEnter(_) | Packet::GroupLeave(_))) {
            continue;
        }
        let t = p.t + shift;
        if out.last().is_none_or(|&l| t - l > FRAME) {
            out.push(t);
        }
    }
    out
}
