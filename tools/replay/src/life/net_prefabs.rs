//! Every net id vanilla's stream named in a snapshot and its prefab, for the server's `rsf.pins`
//! `net_prefabs` (rsf_server::entity::id_pins::pinned_entity): a pin keyed by vanilla's id skips
//! ours' entity under that id when an id shift gave it to another prefab.

use std::collections::BTreeMap;

use rsf_net::Packet;

use crate::plan::Plan;

/// First snapshot's prefab per uid (a server run never reuses an id).
pub fn net_prefabs(plan: &Plan, out: &mut BTreeMap<u64, u32>) {
    for p in &plan.session.packets {
        if let Some(Packet::Entities(e)) = p.packet()
            && let Some(n) = &e.entity.base_networkable
        {
            out.entry(n.uid.0).or_insert(n.prefab_id);
        }
    }
}
