use std::collections::HashSet;
use std::sync::Arc;

use capdiff::names::Names;
use capdiff::session::{Pkt, Session};
use rsf_net::{Direction, Entities, EntityPosition, Packet};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, Entity, Item, WorldItem};

use crate::plan::{Life, Plan};

const ITEM: u32 = 7;

fn pkt(t: f64, packet: Packet) -> Pkt {
    Pkt { t, dir: Direction::ServerToClient, ty: String::new(), len: 0, raw: Vec::new(), decoded: Some(Arc::new(packet)), shared: false, label: String::new(), unheard: false, frame_t: None, frame_time: None, frame_stamped: false, send_time: None, conn: 0 }
}

/// A world item's snapshot and a position in the same frame.
fn at_rest(t: f64, id: u64) -> [Pkt; 2] {
    let entity = Entity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(id), group: 0, prefab_id: ITEM })),
        base_entity: Some(Box::new(BaseEntity::default())),
        world_item: Some(Box::new(WorldItem { item: Some(Box::new(Item::default())) })),
        ..Default::default()
    };
    let position = EntityPosition { id, position: Default::default(), rotation: Default::default(), time: 0.0, parent: None };
    [pkt(t, Packet::Entities(Box::new(Entities { num: 0, entity }))), pkt(t + 0.01, Packet::EntityPosition(Box::new(position)))]
}

#[test]
fn a_saved_world_item_is_no_egg() {
    let packets = [at_rest(6.0, 200), at_rest(7.0, 300)].into_iter().flatten().collect();
    let session = Session { conn: 1, start: 0.0, userid: 1, own_id: Some(500), packets, notes: Vec::new() };
    let plan = Plan { session, ready: 0.0, join: Vec::new(), lives: Vec::new() };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([(ITEM, "assets/prefabs/misc/burlap sack/generic_world.prefab".to_owned())]);
    let times = |saved: &HashSet<u64>| super::eggs(&plan, &life, saved, &names).iter().map(|e| e.t).collect::<Vec<_>>();
    assert_eq!(times(&HashSet::new()), [1.0, 2.0]);
    assert_eq!(times(&[200].into()), [2.0]);
}
