//! Vanilla's `UpdateRichPresenceState` sends to each member's own player (pins
//! `presence_sends_by_user`, rsf_server::entity::life_story): each one is an `UpdateTimeCategory`
//! that changed the category (or the life's first). A member with none still gets its key: its
//! category did not change while connected.

use std::collections::BTreeMap;

use capdiff::names::Names;
use rsf_net::{Direction, Packet};

use crate::group::Group;

/// `{userid: [[t, category], …]}` on the pins' clock, ascending.
pub fn by_user(g: &Group, names: &Names) -> BTreeMap<String, Vec<[f64; 2]>> {
    let origin = g.origin();
    let mut out: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    for m in &g.members {
        let s = &m.plan.session;
        let sends = out.entry(s.userid.to_string()).or_default();
        let Some(own) = s.own_id else { continue };
        for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
            if let Some(Packet::RpcMessage(r)) = p.packet()
                && r.entity == own
                && names.get(r.name_id) == "updaterichpresencestate"
                && let Some(cat) = r.args.get(..4)
            {
                let cat = i32::from_le_bytes([cat[0], cat[1], cat[2], cat[3]]);
                sends.push([s.start + p.t - origin, f64::from(cat)]);
            }
        }
    }
    for v in out.values_mut() {
        v.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    out
}
