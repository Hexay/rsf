//! The server's `rsf.pins` `warm_caches` (rsf_server::entity::warm_cache): entities whose first
//! `Entities` send in the capture, on any connection, went unordered. FilterPairsForThreads sends a
//! chain unordered only when all of it has a valid `_NetworkCache`, and only sends fill one, so a
//! connection before the capture (the vanilla server's uptime) had serialized it and nothing
//! invalidated it since. An in-window spawn never qualifies (its first send serializes, ordered),
//! but unsaved pre-capture ones do: NPCs, their held items, animals (gather8-auto-s6: none saved).

use std::collections::{BTreeSet, HashSet};

use rsf_net::{Direction, Packet};

use crate::plan::Plan;

/// The uids, ascending. `plan` holds every connection's lines (a group's `merged`).
pub fn warm_caches(plan: &Plan) -> BTreeSet<u64> {
    let mut seen = HashSet::new();
    let mut warm = BTreeSet::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::Entities(msg)) = p.packet() else { continue };
        let Some(n) = &msg.entity.base_networkable else { continue };
        if seen.insert(n.uid.0) && msg.num == rsf_net::UNORDERED {
            warm.insert(n.uid.0);
        }
    }
    warm
}
