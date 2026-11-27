//! `rsf.pins` `modifiers_unsent_users`: the players whose modifiers were still dirty when the
//! window opened (rsf_server::persist::sleeper). A live window's sleepers had theirs sent in an
//! earlier window, unless vanilla booted since (its `Load` dirties every sleeper's), which only
//! the capture shows: `PlayerModifiers.SendChangesToClient` sending at the first update after
//! FinishLoading. Measured over the regress set, those sends land within 0.44 s; the next
//! dirtying event at least 5.7 s later.

use std::collections::{BTreeMap, BTreeSet};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};

use crate::group::Group;

const FIRST_UPDATE: f64 = 1.0;

/// The userids of `g`'s members who joined in the window to an `UpdateModifiers` at once.
pub fn unsent_users(g: &Group, names: &Names) -> Vec<u64> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for m in &g.members {
        let user = m.plan.session.userid;
        if !seen.insert(user) || m.preconnected {
            continue;
        }
        let fl = m.life.finish_loading;
        let sent = m.plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient).any(|p| {
            p.t >= fl - 0.05
                && p.t <= fl + FIRST_UPDATE
                && matches!(p.packet(), Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "updatemodifiers")
        });
        if sent {
            out.push(user);
        }
    }
    out
}

/// `enter_games_by_user`: when each of vanilla's updates that ran EnterGame in the window began,
/// pins' clock seconds (rsf_server::entity::admission: the join's update grid counts from it).
pub fn enter_games(g: &Group) -> BTreeMap<String, Vec<f64>> {
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for m in &g.members {
        let shift = m.unix(0.0) - g.origin();
        let pk = &m.plan.session.packets;
        let fls = m.plan.lives.iter().map(|l| l.finish_loading).filter(|&t| t >= m.life.finish_loading && t <= m.life.end);
        let starts = fls.filter_map(|t| pk.iter().position(|p| p.t == t && p.dir == Direction::ServerToClient)).map(|i| update_start(pk, i));
        out.entry(m.plan.session.userid.to_string()).or_default().extend(starts.map(|t| t + shift));
    }
    out.retain(|_, v| !v.is_empty());
    out
}

/// The first send of the update whose FinishLoading is `pk[fl]`: back over its snapshot's
/// `Entities` and its UpdateSubscriptions' group messages, to the join's own sends (the FinishLoading
/// trails the update's start by the snapshot flush, ~20 ms).
fn update_start(pk: &[capdiff::session::Pkt], fl: usize) -> f64 {
    let mut start = pk[fl].t;
    for p in pk[..fl].iter().rev().filter(|p| p.dir == Direction::ServerToClient) {
        match p.packet(){
            Some(Packet::Entities(_) | Packet::GroupEnter(_) | Packet::GroupLeave(_) | Packet::GroupDestroy(_)) => start = p.t,
            Some(Packet::RpcMessage(_) | Packet::ConsoleReplicatedVars(_) | Packet::ConsoleCommandS2C(_)) => break,
            _ => {}
        }
    }
    start
}
