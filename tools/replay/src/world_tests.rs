use std::collections::HashSet;

use capdiff::names::Names;
use capdiff::session::{Pkt, Session};
use rsf_net::{DestroyMode, Direction, Entities, EntityDestroy, GroupEnter, Packet};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, BasePlayer, Entity, ParentInfo};

use super::runtime_world;
use crate::plan::{Life, Plan};

fn pkt(t: f64, packet: Packet) -> Pkt {
    Pkt {
        t,
        dir: Direction::ServerToClient,
        ty: String::new(),
        len: 0,
        raw: Vec::new(),
        packet: Some(packet),
        shared: false,
        label: String::new(),
        unheard: false,
        frame_t: None,
        frame_time: None,
    }
}

fn ent(t: f64, uid: u64, f: impl FnOnce(&mut Entity)) -> Pkt {
    let mut e = Entity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(uid), group: 0, prefab_id: 7 })),
        base_entity: Some(Box::new(BaseEntity::default())),
        ..Default::default()
    };
    f(&mut e);
    pkt(t, Packet::Entities(Box::new(Entities { num: 0, entity: e })))
}

fn destroy(t: f64, id: u64) -> Pkt {
    pkt(t, Packet::EntityDestroy(Box::new(EntityDestroy { id, mode: DestroyMode::NONE })))
}

#[test]
fn runtime_world_keeps_unsaved_roots_alive_at_the_life_and_times_fresh_ones() {
    let packets = vec![
        ent(1.0, 100, |_| {}),
        ent(1.0, 200, |_| {}),
        ent(1.0, 201, |_| {}),
        ent(1.0, 500, |e| e.base_player = Some(Box::new(BasePlayer::default()))),
        ent(1.0, 600, |e| e.parent = Some(Box::new(ParentInfo { uid: NetworkableId(500), bone: 0 }))),
        destroy(2.0, 100),
        destroy(3.0, 201),
        pkt(6.0, Packet::GroupEnter(Box::new(GroupEnter(9)))),
        ent(6.5, 650, |_| {}),
        ent(10.0, 800, |_| {}),
        ent(30.0, 900, |_| {}),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(500), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let saved: HashSet<u64> = [100, 700].into();
    let w = runtime_world(&plan, &life, &saved, &Names::default());
    let got: Vec<(u64, Option<f64>)> = w.world.iter().map(|p| (p.uid, p.at)).collect();
    assert_eq!(got, vec![(200, None), (650, None), (800, Some(5.0))]);
    assert_eq!(w.gone, vec![100]);
    // Above every saved uid, a group burst's new uid was spawned after the save.
    let w = runtime_world(&plan, &life, &[100].into(), &Names::default());
    assert_eq!(w.world.iter().find(|p| p.uid == 650).and_then(|p| p.at), Some(1.5));
}

#[test]
fn a_uid_past_the_windows_base_is_never_a_boot_pin() {
    let packets = vec![
        ent(1.0, 200, |_| {}),
        ent(1.0, 300, |_| {}),
        ent(4.0, 900, |_| {}),
        pkt(6.0, Packet::GroupEnter(Box::new(GroupEnter(9)))),
        ent(6.5, 650, |_| {}),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: None, packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let saved: HashSet<u64> = [1000].into();
    let w = super::runtime_world_since(&plan, &life, &saved, &Names::default(), Some(250));
    let got: Vec<(u64, Option<f64>)> = w.world.iter().map(|p| (p.uid, p.at)).collect();
    assert_eq!(got, vec![(200, None), (300, Some(0.0)), (650, Some(1.5)), (900, Some(0.0))]);
}

#[test]
fn a_boot_pin_older_than_the_newest_saved_entity_is_unsaved() {
    let packets = vec![
        ent(1.0, 200, |_| {}),
        ent(1.0, 300, |_| {}),
        ent(1.0, 650, |_| {}),
        pkt(6.0, Packet::GroupEnter(Box::new(GroupEnter(9)))),
        ent(10.0, 800, |_| {}),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: None, packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let saved: HashSet<u64> = [300].into();
    let w = runtime_world(&plan, &life, &saved, &Names::default());
    let got: Vec<(u64, bool)> = w.world.iter().map(|p| (p.uid, p.unsaved)).collect();
    assert_eq!(got, vec![(200, true), (650, false), (800, false)]);
}

#[test]
fn a_pickup_spawned_itemless_inside_a_group_window_is_fresh() {
    let with_item = |e: &mut Entity| e.world_item = Some(Box::default());
    let packets = vec![
        ent(1.0, 100, |_| {}),
        pkt(6.0, Packet::GroupEnter(Box::new(GroupEnter(9)))),
        ent(7.0, 300, with_item),
        ent(7.5, 400, |_| {}),
        ent(7.53, 400, with_item),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(500), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let w = runtime_world(&plan, &life, &HashSet::new(), &Names::default());
    let got: Vec<(u64, Option<f64>)> = w.world.iter().map(|p| (p.uid, p.at)).collect();
    assert_eq!(got, vec![(100, None), (300, None), (400, Some(2.5))]);
}

#[test]
fn a_junkpile_sink_pins_its_time_and_the_group_cleared_in_that_frame() {
    let sink_rpc = |t: f64, entity: u64| {
        pkt(t, Packet::RpcMessage(Box::new(rsf_net::RpcMessage { entity, name_id: 77, args: Vec::new() })))
    };
    let packets = vec![
        ent(1.0, 300, |_| {}),
        ent(1.0, 301, |_| {}),
        ent(1.0, 302, |_| {}),
        destroy(7.0, 302),
        destroy(9.0, 301),
        destroy(9.0, 301),
        sink_rpc(9.0, 300),
        destroy(31.0, 300),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(500), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 40.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([(77, "client_startsink".to_owned())]);
    let w = runtime_world(&plan, &life, &HashSet::new(), &names);
    let pile = w.world.iter().find(|p| p.uid == 300).map(|p| (p.sink, p.sink_group.clone()));
    assert_eq!(pile, Some((Some(4.0), vec![301])));
}

#[test]
fn a_recorded_spawn_time_replaces_the_first_seen_guess() {
    use capdiff::session::Spawn;
    let packets = vec![ent(1.0, 100, |_| {}), ent(10.0, 300, |_| {}), ent(10.0, 302, |_| {}), ent(15.0, 301, |_| {})];
    let plan = Plan {
        session: Session { conn: 1, start: 1000.0, userid: 1, own_id: None, packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let mut w = runtime_world(&plan, &life, &[100].into(), &Names::default());
    let spawn = |t: f64, uid: u64| Spawn { t: 1000.0 + t, uid, load: false };
    super::apply_spawn_times(&mut w, &[spawn(9.5, 301), spawn(2.0, 302)], &plan, &life);
    let got: Vec<(u64, Option<f64>)> = w.world.iter().map(|p| (p.uid, p.at)).collect();
    // 301 (first seen late, bracketed) spawned at 4.5 s; 302, guessed fresh, existed at boot.
    assert_eq!(got, vec![(300, Some(5.0)), (301, Some(4.5)), (302, None)]);
}

#[test]
fn a_uid_between_two_spawned_in_the_life_is_timed_by_them() {
    let packets = vec![
        ent(1.0, 100, |_| {}),
        pkt(6.0, Packet::GroupEnter(Box::new(GroupEnter(9)))),
        ent(10.0, 300, |_| {}),
        ent(12.0, 500, |_| {}),
        pkt(14.0, Packet::GroupEnter(Box::new(GroupEnter(9)))),
        ent(14.5, 400, |_| {}),
        ent(14.5, 600, |_| {}),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(900), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let w = runtime_world(&plan, &life, &HashSet::new(), &Names::default());
    let got: Vec<(u64, Option<f64>)> = w.world.iter().map(|p| (p.uid, p.at)).collect();
    assert_eq!(got, vec![(100, None), (300, Some(5.0)), (400, Some(5.0)), (500, Some(7.0)), (600, None)]);
}
