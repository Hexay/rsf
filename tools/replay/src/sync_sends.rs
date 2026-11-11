//! When vanilla sent each entity's `PackedSyncVar` (rsf_server pins `sync_sends`): the queue's
//! send trails the setter by `WarmupSyncVars`' 0.0333 s, so these place unsaved invoke phases
//! that set a sync var (`DeepSeaManager.ServerTick`). On vanilla's `Time.time`, as ClockTap's
//! ticks: the save gap is held before the window, so the pins' clock would put the window's last
//! runs after the end save.

use std::collections::BTreeMap;

use rsf_net::{Direction, Packet};

use crate::plan::Plan;

/// One send reaches each subscriber in the same frame.
const SAME_RUN: f64 = 0.1;

/// Entity net id (string keys: rsf_server::gather::pins) → `Time.time` of each send (`anchor`:
/// warped − `Time.time`, `warp::wall_offsets`' first offset).
pub fn sync_sends(plan: &Plan, anchor: f64) -> BTreeMap<String, Vec<f64>> {
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::PackedSyncVar(s)) = &p.packet else { continue };
        let t = plan.session.start + p.t - anchor;
        let runs = out.entry(s.entity.to_string()).or_default();
        if runs.last().is_none_or(|&l| t - l > SAME_RUN) {
            runs.push(t);
        }
    }
    out
}
