//! The server's `rsf.pins` `player_view_angles` and `player_missions` (rsf_server::entity::player_pins):
//! players' state from before the window, read off vanilla's first snapshots of them.

use std::collections::{BTreeMap, HashSet};

use base64::Engine;
use rsf_net::{Direction, Packet};

use crate::plan::Plan;

/// (uid → its first snapshot's `baseEntity.rot`, userid → base64 `missions` of its first owner
/// snapshot). Owner snapshots are the ones carrying `metabolism`; one with `missions` before the
/// owner's EnterGame means PlayerState held them already. `plan` holds every connection's lines.
pub fn player_state(plan: &Plan) -> (BTreeMap<u64, [f32; 3]>, BTreeMap<u64, String>) {
    let (mut seen, mut owners) = (HashSet::new(), HashSet::new());
    let (mut view, mut missions) = (BTreeMap::new(), BTreeMap::new());
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let Some(Packet::Entities(msg)) = p.packet() else { continue };
        let (Some(n), Some(bp)) = (&msg.entity.base_networkable, &msg.entity.base_player) else { continue };
        if seen.insert(n.uid.0)
            && let Some(r) = msg.entity.base_entity.as_ref().map(|b| &b.rot)
            && (r.x, r.y, r.z) != (0.0, 0.0, 0.0)
        {
            view.insert(n.uid.0, [r.x, r.y, r.z]);
        }
        if bp.metabolism.is_some() && owners.insert(bp.userid)
            && let Some(m) = &bp.missions
            && let Ok(bytes) = rsf_proto::Message::to_bytes(m.as_ref())
        {
            missions.insert(bp.userid, base64::engine::general_purpose::STANDARD.encode(bytes));
        }
    }
    (view, missions)
}
