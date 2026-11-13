//! `rsf.pins` `modifiers_unsent_users`: the players whose modifiers were still dirty when the
//! window opened (rsf_server::persist::sleeper). A live window's sleepers had theirs sent in an
//! earlier window, unless vanilla booted since (its `Load` dirties every sleeper's), which only
//! the capture shows: `PlayerModifiers.SendChangesToClient` sending at the first update after
//! FinishLoading. Measured over the regress set, those sends land within 0.44 s; the next
//! dirtying event at least 5.7 s later.

use std::collections::BTreeSet;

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
