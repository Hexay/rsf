//! When vanilla's `HackableLockedCrate.HackProgress` invoke ran, per crate (rsf_server::loot::hackable
//! pins `hack_ticks`): the save does not carry the 1 s invoke's phase. Only runs some client
//! saw are on the wire; the server snaps its own grid to the nearest one.

use std::collections::BTreeMap;

use capdiff::names::Names;
use rsf_net::{Direction, Packet};

use crate::plan::Plan;

/// One run's broadcast reaches each subscriber in the same frame.
const SAME_RUN: f64 = 0.1;

/// Crate uid (string keys: rsf_server::gather::pins) → pins'-clock seconds (`origin` = the
/// clock's zero, unix seconds) of each `UpdateHackProgress` with progress > 0 (0 is
/// `StartHacking`'s, answering the client's `RPC_Hack`).
pub fn hack_ticks(plan: &Plan, names: &Names, origin: f64) -> BTreeMap<String, Vec<f64>> {
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::RpcMessage(r)) = &p.packet else { continue };
        if names.get(r.name_id) != "updatehackprogress" || r.args.get(..4).is_none_or(|a| a == [0; 4]) {
            continue;
        }
        let t = plan.session.start + p.t - origin;
        let runs = out.entry(r.entity.to_string()).or_default();
        if runs.last().is_none_or(|&l| t - l > SAME_RUN) {
            runs.push(t);
        }
    }
    out
}
