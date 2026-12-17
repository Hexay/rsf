use std::collections::HashSet;

use capdiff::names::Names;
use capdiff::session::{Pkt, Session};
use rsf_net::{DestroyMode, Direction, Entities, EntityDestroy, Packet, RpcMessage};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseNetworkable, Entity};

use super::{SavedDespawn, saved_despawns};
use crate::plan::{Life, Plan};

const ITEM: u32 = 7;
const BARREL: u32 = 8;
const CHICKEN_CORPSE: u32 = 9;

fn pkt(t: f64, dir: Direction, packet: Packet) -> Pkt {
    Pkt { t, dir, ty: String::new(), len: 0, raw: Vec::new(), decoded: Some(std::sync::Arc::new(packet)), shared: false, label: String::new(), unheard: false, frame_t: None, frame_time: None, frame_stamped: false, send_time: None, conn: 0 }
}

fn ent(t: f64, uid: u64, prefab_id: u32) -> Pkt {
    let e = Entity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(uid), group: 0, prefab_id })),
        ..Default::default()
    };
    pkt(t, Direction::ServerToClient, Packet::Entities(Box::new(Entities { num: 0, entity: e })))
}

fn destroy(t: f64, id: u64) -> Pkt {
    pkt(t, Direction::ServerToClient, Packet::EntityDestroy(Box::new(EntityDestroy { id, mode: DestroyMode::NONE })))
}

#[test]
fn a_probed_timer_on_a_saved_entity_in_the_window_is_a_despawn() -> Result<(), serde_json::Error> {
    let calls = [(9.0, "DroppedItem.IdleDestroy", 200), (12.0, "DroppedItem.IdleDestroy", 201), (13.0, "DroppedItem.IdleDestroy", 202), (14.0, "BaseNetworkable.Kill", 203), (15.0, "BaseCorpse.RemoveCorpse", 203)];
    let recs = calls
        .iter()
        .map(|&(t, f, ent)| serde_json::from_value::<crate::probes::Rec>(serde_json::json!({"t": t, "seq": 0, "fn": f, "ent": ent})))
        .collect::<Result<Vec<_>, _>>()?;
    let saved: HashSet<u64> = [200, 201, 203].into();
    // 200 ran before the origin, 202 is not saved, 203's Kill is no timer.
    let got = super::probed_despawns(&recs, 10.0, &saved);
    assert_eq!(got, vec![SavedDespawn { uid: 201, at: 2.0 }, SavedDespawn { uid: 203, at: 5.0 }]);
    Ok(())
}

#[test]
fn a_probed_despawn_adds_only_what_the_wire_lacks_inside_the_window() {
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let wire = vec![SavedDespawn { uid: 300, at: 3.0 }];
    let probed = [SavedDespawn { uid: 300, at: 3.5 }, SavedDespawn { uid: 301, at: 4.0 }, SavedDespawn { uid: 302, at: 15.0 }];
    // 300's wire destroy stands; 302 ran out after the window.
    let got = super::with_probed(wire, &probed, &life);
    assert_eq!(got, vec![SavedDespawn { uid: 300, at: 3.0 }, SavedDespawn { uid: 301, at: 4.0 }]);
}

#[test]
fn a_saved_dropped_item_destroyed_untouched_in_the_window_is_a_timer_run_out() {
    let pickup = RpcMessage { entity: 102, name_id: 1, args: Vec::new() };
    let packets = vec![
        ent(1.0, 100, ITEM),
        ent(1.0, 101, ITEM),
        ent(1.0, 102, ITEM),
        ent(1.0, 103, BARREL),
        ent(1.0, 104, ITEM),
        ent(1.0, 105, CHICKEN_CORPSE),
        destroy(2.0, 101),
        pkt(6.0, Direction::ClientToServer, Packet::RpcMessage(Box::new(pickup))),
        destroy(6.1, 102),
        destroy(7.0, 103),
        destroy(8.0, 100),
        destroy(8.0, 100),
        destroy(9.0, 104),
        destroy(10.0, 105),
        destroy(30.0, 100),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(500), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let saved: HashSet<u64> = [100, 101, 102, 103, 105].into();
    let names = Names::from_pairs([
        (ITEM, "assets/prefabs/misc/burlap sack/generic_world.prefab".to_owned()),
        (BARREL, "assets/bundled/prefabs/radtown/loot_barrel_1.prefab".to_owned()),
        (CHICKEN_CORPSE, "assets/rust.ai/agents/chicken/chicken.corpse.prefab".to_owned()),
    ]);
    let got = saved_despawns(&plan, &life, &saved, &names);
    // 101 went before the window, 102 was picked up, 103 is no timed prefab, 104 is not saved.
    assert_eq!(got, vec![SavedDespawn { uid: 100, at: 3.0 }, SavedDespawn { uid: 105, at: 5.0 }]);
}
