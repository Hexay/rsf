//! Vanilla's uid of the item each `inventory.giveid` made (pins `given_uids_by_user`, rsf_server
//! `entity::player_pins`): ours' n-th give of the player is the same command, so vanilla's spoil
//! jobs on that uid are those of ours' item. A player's give is matched only by its packets: the
//! one new uid of that item and amount in the player's inventory updates before their next
//! command or RPC. A give that merged into a stack, or one of several, has none.

use std::collections::{BTreeMap, HashSet};

use capdiff::names::Names;
use capdiff::session::Pkt;
use rsf_net::{Direction, Packet};
use rsf_proto::generated::protobuf::UpdateItemContainer;
use rsf_proto::{Limits, Message};

use crate::group::Group;

/// A give's item and vanilla's uid for it (0: not known).
type Give = (i32, u64);

/// `{userid: [[itemid, uid], …]}`: every `inventory.giveid` of the player in the window, in order.
pub fn by_user(g: &Group, names: &Names) -> BTreeMap<String, Vec<Give>> {
    let mut members: Vec<_> = g.members.iter().collect();
    members.sort_by(|a, b| a.plan.session.start.total_cmp(&b.plan.session.start));
    let mut out: BTreeMap<String, Vec<Give>> = BTreeMap::new();
    for m in members {
        let s = &m.plan.session;
        let is_update = |id: u32| names.get(id) == "updateditemcontainer";
        out.entry(s.userid.to_string()).or_default().extend(gives(&s.packets, (m.life.finish_loading, m.life.end), is_update));
    }
    out.retain(|_, v| v.iter().any(|g| g.1 != 0));
    out
}

fn parse(command: &str) -> Option<(i32, i32)> {
    let mut w = command.split_whitespace().map(|w| w.trim_matches('"'));
    if !w.next()?.eq_ignore_ascii_case("inventory.giveid") {
        return None;
    }
    Some((w.next()?.parse().ok()?, w.next().map_or(Some(1), |n| n.parse().ok())?))
}

fn gives(packets: &[Pkt], (from, to): (f64, f64), is_update: impl Fn(u32) -> bool) -> Vec<Give> {
    let mut out: Vec<Give> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut open: Option<i32> = None;
    // A give no inventory update has followed yet: the next update may show its item too.
    let mut unshown = false;
    for p in packets.iter().filter(|p| p.t < to) {
        match (p.packet(), p.dir) {
            (Some(Packet::ConsoleCommandC2S(c)), Direction::ClientToServer) => {
                open = None;
                if let Some((itemid, amount)) = parse(&c.0).filter(|_| p.t >= from) {
                    out.push((itemid, 0));
                    open = (!unshown).then_some(amount);
                    unshown = true;
                }
            }
            (Some(Packet::RpcMessage(_)), Direction::ClientToServer) => open = None,
            (Some(Packet::RpcMessage(r)), Direction::ServerToClient) if is_update(r.name_id) => {
                let Ok(u) = UpdateItemContainer::decode(&r.args, Limits::NONE) else { continue };
                unshown = false;
                let new: Vec<_> = u.container.iter().flat_map(|c| &c.contents).filter(|i| seen.insert(i.uid.0)).collect();
                let (Some(amount), Some(give)) = (open, out.last_mut()) else { continue };
                let mut hits = new.iter().filter(|i| (i.itemid, i.amount) == (give.0, amount));
                if let Some(hit) = hits.next() {
                    give.1 = if hits.next().is_none() { hit.uid.0 } else { 0 };
                    open = None;
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
#[path = "give_uids_tests.rs"]
mod tests;
