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
                && matches!(&p.packet, Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "updatemodifiers")
        });
        if sent {
            out.push(user);
        }
    }
    out
}

/// `enter_games_by_user`: when vanilla sent each FinishLoading in the window, pins' clock seconds
/// (rsf_server::entity::admission: the join's update grid counts from it).
pub fn enter_games(g: &Group) -> BTreeMap<String, Vec<f64>> {
    let mut out: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for m in &g.members {
        let shift = m.unix(0.0) - g.origin();
        let fls = m.plan.lives.iter().map(|l| l.finish_loading).filter(|&t| t >= m.life.finish_loading && t <= m.life.end);
        out.entry(m.plan.session.userid.to_string()).or_default().extend(fls.map(|t| t + shift));
    }
    out.retain(|_, v| !v.is_empty());
    out
}
