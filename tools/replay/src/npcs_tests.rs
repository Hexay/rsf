use std::collections::HashSet;

use capdiff::names::Names;
use capdiff::session::{Pkt, Session};
use rsf_net::{DestroyMode, Direction, Entities, EntityDestroy, GroupChange, Packet, RpcMessage};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, BasePlayer, Entity, ParentInfo};
use rsf_proto::generated::unityengine::Vector3;

use super::npcs;
use crate::plan::{Life, Plan};

const SCARECROW: u32 = 1;
const SICKLE: u32 = 2;
const SIGNAL: u32 = 100;
const JUST_ATTACKED: u32 = 101;

fn pkt(t: f64, packet: Packet) -> Pkt {
    Pkt { t, dir: Direction::ServerToClient, ty: String::new(), len: 0, raw: Vec::new(), decoded: Some(std::sync::Arc::new(packet)), shared: false, label: String::new(), unheard: false, frame_t: None, frame_time: None, frame_stamped: false, send_time: None, conn: 0 }
}

fn ent(t: f64, uid: u64, prefab: u32, x: f32, flags: i32, parent: u64) -> Pkt {
    let e = Entity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(uid), group: 42 + x as u32, prefab_id: prefab })),
        base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x, y: 0.0, z: 0.0 }, flags, ..Default::default() })),
        base_player: (parent == 0).then(|| Box::new(BasePlayer { userid: 5, ..Default::default() })),
        parent: (parent != 0).then(|| Box::new(ParentInfo { uid: NetworkableId(parent), bone: 7 })),
        ..Default::default()
    };
    pkt(t, Packet::Entities(Box::new(Entities { num: 0, entity: e })))
}

fn destroy(t: f64, id: u64) -> Pkt {
    pkt(t, Packet::EntityDestroy(Box::new(EntityDestroy { id, mode: DestroyMode::NONE })))
}

fn rpc(t: f64, entity: u64, name_id: u32) -> Pkt {
    pkt(t, Packet::RpcMessage(Box::new(RpcMessage { entity, name_id, args: vec![0; 4] })))
}

#[test]
fn npcs_pin_children_state_changes_signals_and_real_leaves_only() {
    let packets = vec![
        ent(1.0, 10, SCARECROW, 0.0, 0, 0),
        ent(1.0, 11, SICKLE, 0.0, 1024, 10),
        ent(6.0, 10, SCARECROW, 0.0, 512, 0),
        rpc(7.0, 10, SIGNAL),
        rpc(7.5, 10, JUST_ATTACKED),
        destroy(8.0, 10),
        ent(8.2, 10, SCARECROW, 1.0, 512, 0),
        destroy(12.0, 10),
        destroy(14.0, 10),
        pkt(14.01, Packet::GroupChange(Box::new(GroupChange { id: 10, group: 77 }))),
        pkt(14.01, Packet::GroupChange(Box::new(GroupChange { id: 10, group: 77 }))),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(500), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([
        (SCARECROW, "assets/prefabs/npc/scarecrow/scarecrow.prefab".to_owned()),
        (SICKLE, "assets/prefabs/weapons/sickle/sickle.entity.prefab".to_owned()),
        (SIGNAL, "signalfromserverex".to_owned()),
        (JUST_ATTACKED, "client_setjustattacked".to_owned()),
    ]);
    let n = npcs(&plan, &life, &HashSet::new(), &names);
    assert_eq!(n.iter().map(|a| (a.uid, a.parent)).collect::<Vec<_>>(), vec![(10, 0), (11, 10)]);
    let s = &n[0];
    assert_eq!(s.start.map(|s| s.t), Some(-4.0));
    assert_eq!(s.track.iter().map(|s| (s.t * 10.0).round()).collect::<Vec<_>>(), vec![10.0, 32.0]);
    assert_eq!(s.snaps.iter().map(|s| s.t).collect::<Vec<_>>(), vec![1.0], "the flag change; the move is a track step");
    assert_eq!(s.rpcs.iter().map(|r| r.t).collect::<Vec<_>>(), vec![2.0], "SetJustAttacked is the server's own");
    assert_eq!(s.leaves, vec![7.0], "the destroys before a regroup snapshot or in a GroupChange's frame are switches");
    assert_eq!(s.regroups.iter().map(|r| (r.group, (r.t * 100.0).round())).collect::<Vec<_>>(), vec![(77, 901.0)]);
    assert!(!n[1].snapshot.is_empty());
}

#[test]
fn a_per_subscriber_loop_pins_once_and_a_repeat_to_the_same_conn_twice() {
    let mut last = super::Echoes::new();
    let sent: Vec<bool> = [(1.0, 7, 1), (1.00001, 7, 2), (1.00002, 7, 3), (1.00003, 7, 1), (1.5, 7, 2), (1.50001, 8, 3)]
        .into_iter()
        .map(|(t, name, conn)| super::echo(&mut last, 10, t, conn, name, b"ab"))
        .collect();
    assert_eq!(sent, vec![false, true, true, false, false, false], "conn 1 twice is two sends; a later frame or another RPC is new");
}
