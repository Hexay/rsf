use std::sync::Arc;

use capdiff::session::{Pkt, Session};
use rsf_net::{Direction, Entities, EntityPosition, Packet};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, Entity};
use rsf_proto::generated::unityengine::Vector3;

use super::{SavedPlaces, unseen_moves};
use crate::plan::{Life, Plan};

const UID: u64 = 200;
const START: f64 = 1000.0;
const JOINED: f64 = 5.0;

fn pkt(t: f64, packet: Packet) -> Pkt {
    Pkt { t, dir: Direction::ServerToClient, ty: String::new(), len: 0, raw: Vec::new(), decoded: Some(Arc::new(packet)), shared: false, label: String::new(), unheard: false, frame_t: None, frame_time: None, frame_stamped: false, send_time: None, conn: 1 }
}

fn shown(t: f64, x: f32) -> Pkt {
    let entity = Entity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(UID), group: 42, prefab_id: 7 })),
        base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x, y: 0.0, z: 0.0 }, ..Default::default() })),
        ..Default::default()
    };
    pkt(t, Packet::Entities(Box::new(Entities { num: 0, entity })))
}

fn moved(t: f64, x: f32) -> Pkt {
    pkt(t, Packet::EntityPosition(Box::new(EntityPosition { id: UID, position: Vector3 { x, y: 0.0, z: 0.0 }, ..Default::default() })))
}

/// Where a body saved at x = 1 is put, by the player's packets.
fn put(packets: Vec<Pkt>, since: Option<f64>) -> Option<f32> {
    let session = Session { conn: 1, start: START, userid: 701, own_id: None, packets, notes: Vec::new() };
    let plan = Plan { session, ready: 0.0, join: Vec::new(), lives: Vec::new() };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: JOINED, end: 20.0, end_reason: "test", dead: false };
    let moves = unseen_moves(&plan, &life, &SavedPlaces::from([(UID, [1.0, 0.0, 0.0])]), since);
    assert!(moves.len() <= 1);
    moves.first().map(|m| m.pos[0])
}

/// gather8-auto-s12: a scrap heli settled between the save and the first join.
#[test]
fn a_body_first_shown_elsewhere_moved_unseen() {
    assert_eq!(put(vec![shown(4.0, 1.5)], None), Some(1.5));
    assert_eq!(put(vec![shown(9.0, 1.5), shown(10.0, 3.0)], None), Some(1.5));
    assert_eq!(put(vec![shown(4.0, 1.0), moved(9.0, 2.0)], None), None);
}

#[test]
fn a_joining_player_sees_it_still_moving() {
    assert_eq!(put(vec![shown(3.0, 1.5), moved(4.0, 1.75), moved(6.0, 2.0)], None), Some(1.75));
}

#[test]
fn a_body_watched_before_the_live_save_is_where_the_save_has_it() {
    assert_eq!(put(vec![shown(1.0, 0.5), shown(9.0, 1.5)], Some(START + 2.0)), None);
    assert_eq!(put(vec![shown(4.0, 1.5)], Some(START + 2.0)), Some(1.5));
}
