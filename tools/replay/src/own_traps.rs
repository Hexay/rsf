//! Bear traps and landmines spring by themselves in ours (rsf-server `deployable/traps/trigger.rs`):
//! a probed hit of theirs on a player pinned as a bite would land twice.

use std::collections::HashSet;

use capdiff::names::Names;
use capdiff::session::Pkt;
use rsf_net::Packet;

use crate::animals::Bite;

const TRAPS: [&str; 2] = ["assets/prefabs/deployable/bear trap/beartrap.prefab", "assets/prefabs/deployable/landmine/landmine.prefab"];

/// Drops the traps' hits on players from `bites`. `packets`: every connection's; whoever was hit had the trap in sight.
pub fn drop_own(bites: &mut Vec<Bite>, packets: &[Pkt], names: &Names) {
    let traps: HashSet<u64> = packets.iter().filter_map(|p| trap(p, names)).collect();
    bites.retain(|b| b.target != 0 || !traps.contains(&b.attacker));
}

fn trap(p: &Pkt, names: &Names) -> Option<u64> {
    let Some(Packet::Entities(e)) = p.packet() else { return None };
    let n = e.entity.base_networkable.as_ref()?;
    TRAPS.contains(&names.get(n.prefab_id).as_str()).then_some(n.uid.0)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rsf_net::{Direction, Entities};
    use rsf_proto::generated::global::NetworkableId;
    use rsf_proto::generated::protobuf::{BaseNetworkable, Entity};

    use super::*;
    use crate::animals::BITE;

    fn seen(uid: u64, prefab_id: u32) -> Pkt {
        let n = BaseNetworkable { uid: NetworkableId(uid), group: 42, prefab_id };
        let e = Entity { base_networkable: Some(Box::new(n)), ..Default::default() };
        Pkt {
            t: 1.0,
            dir: Direction::ServerToClient,
            ty: String::new(),
            len: 0,
            raw: Vec::new(),
            decoded: Some(Arc::new(Packet::Entities(Box::new(Entities { num: 0, entity: e })))),
            shared: false,
            label: String::new(),
            unheard: false,
            frame_t: None,
            frame_time: None,
            frame_stamped: false,
            send_time: None,
            conn: 0,
        }
    }

    #[test]
    fn only_a_traps_hit_on_a_player_is_left_to_the_server() {
        let names = Names::from_pairs([
            (1, "assets/rust.ai/agents/bear/bear.prefab".to_owned()),
            (2, TRAPS[0].to_owned()),
            (3, TRAPS[1].to_owned()),
        ]);
        let bite = |attacker, target| Bite { t: 1.0, attacker, target, userid: 7, damage: 50.0, damage_type: BITE, pos: None, victim: 0 };
        let mut bites = vec![bite(10, 0), bite(20, 0), bite(30, 0), bite(20, 99), bite(40, 0)];
        drop_own(&mut bites, &[seen(10, 1), seen(20, 2), seen(30, 3)], &names);
        let left: Vec<(u64, u64)> = bites.iter().map(|b| (b.attacker, b.target)).collect();
        assert_eq!(left, vec![(10, 0), (20, 99), (40, 0)]);
    }
}
