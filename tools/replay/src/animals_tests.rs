use capdiff::names::Names;
use capdiff::session::{Pkt, Session};
use rsf_net::{DestroyMode, Direction, Entities, EntityDestroy, Packet, RpcMessage};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Attack, BaseEntity, BaseNetworkable, Entity, PlayerAttack};
use rsf_proto::generated::unityengine::Vector3;

use super::animals;
use crate::bite_evidence::Evidence;
use crate::plan::{Life, Plan};

const BEAR: u32 = 1;
const SQUIRREL: u32 = 2;
const WOLF: u32 = 3;
const OWN: u64 = 500;

fn pkt(t: f64, packet: Packet) -> Pkt {
    Pkt {
        t,
        dir: Direction::ServerToClient,
        ty: String::new(),
        len: 0,
        raw: Vec::new(),
        decoded: Some(std::sync::Arc::new(packet)),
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

fn ent(t: f64, uid: u64, prefab: u32, x: f32) -> Pkt {
    let e = Entity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(uid), group: 42, prefab_id: prefab })),
        base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x, y: 0.0, z: 0.0 }, ..Default::default() })),
        ..Default::default()
    };
    pkt(t, Packet::Entities(Box::new(Entities { num: 0, entity: e })))
}

fn rpc(t: f64, entity: u64, name_id: u32, args: Vec<u8>) -> Pkt {
    pkt(t, Packet::RpcMessage(Box::new(RpcMessage { entity, name_id, args })))
}

fn directional(x: f32, kind: i32, amount: i32) -> Vec<u8> {
    [x, 0.0, 0.0].iter().flat_map(|f| f.to_le_bytes()).chain(kind.to_le_bytes()).chain(amount.to_le_bytes()).collect()
}

/// train-drive-v1's boar 28920: switched 0.37 s before its first sighting, to nobody; 28923's went to a viewer, which ours has to send itself.
#[test]
fn switches_nobody_received_before_the_first_sighting_are_pinned() {
    let switch = |t, id, group, unheard| Pkt { unheard, ..pkt(t, Packet::GroupChange(Box::new(rsf_net::GroupChange { id, group }))) };
    let packets = vec![
        switch(4.0, 10, 1, true),
        switch(6.0, 10, 2, true),
        switch(6.0, 11, 3, false),
        switch(6.5, 99, 4, true),
        ent(7.0, 10, BEAR, 0.0),
        ent(7.0, 11, BEAR, 0.0),
        switch(8.0, 10, 5, true),
    ];
    let session = Session { conn: 1, start: 0.0, userid: 1, own_id: Some(OWN), packets, notes: Vec::new() };
    let plan = Plan { session, ready: 0.0, join: Vec::new(), lives: Vec::new() };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([(BEAR, "assets/rust.ai/agents/bear/bear.prefab".to_owned())]);
    let a = animals(&plan, &life, &names, &Evidence::default());
    let of = |v: &[crate::regroups::Regroup]| v.iter().map(|r| (r.t, r.group)).collect::<Vec<_>>();
    assert_eq!(a.pins.iter().map(|p| (p.uid, of(&p.unseen), of(&p.regroups))).collect::<Vec<_>>(), [(10, vec![(1.0, 2)], vec![(3.0, 5)]), (11, vec![], vec![])]);
}

#[test]
fn animals_pin_start_track_leaves_montages_and_bites() {
    let packets = vec![
        ent(1.0, 10, BEAR, 0.0),
        ent(1.0, 11, SQUIRREL, 2.0),
        ent(1.0, 12, BEAR, 50.0),
        pkt(2.0, Packet::EntityDestroy(Box::new(EntityDestroy { id: 12, mode: DestroyMode::NONE }))),
        ent(6.0, 10, BEAR, 0.5),
        rpc(7.0, 10, 100, vec![0xab]),
        rpc(8.0, OWN, 101, directional(0.5, 14, 35)),
        rpc(8.5, OWN, 101, directional(0.5, 15, 25)),
        rpc(9.0, 11, 102, Vec::new()),
        pkt(10.0, Packet::EntityDestroy(Box::new(EntityDestroy { id: 10, mode: DestroyMode::NONE }))),
        pkt(11.0, Packet::EntityDestroy(Box::new(EntityDestroy { id: 11, mode: DestroyMode::GIB }))),
        pkt(11.0, Packet::EntityDestroy(Box::new(EntityDestroy { id: 11, mode: DestroyMode::NONE }))),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(OWN), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([
        (BEAR, "assets/rust.ai/agents/bear/bear.prefab".to_owned()),
        (SQUIRREL, "assets/rust.ai/agents/squirrel/squirrel.prefab".to_owned()),
        (100, "cl_playmontagedelayed".to_owned()),
        (101, "directionaldamage".to_owned()),
        (102, "client_setjustattacked".to_owned()),
    ]);
    let a = animals(&plan, &life, &names, &Evidence::default());
    let bear = &a.pins[0];
    assert_eq!(bear.start.map(|s| (s.t, s.group)), Some((-4.0, Some(42))));
    assert_eq!(bear.track.iter().map(|s| s.t).collect::<Vec<_>>(), vec![1.0]);
    assert_eq!(bear.leaves, vec![5.0]);
    assert_eq!(bear.rpcs.iter().map(|r| (r.t, r.args.as_str())).collect::<Vec<_>>(), vec![(2.0, "ab")]);
    assert!(a.pins[1].leaves.is_empty(), "a gib is a kill");
    assert!(a.pins[2].start.is_none(), "destroyed before the life");
    let bites: Vec<(f64, u64, u64, f32)> = a.bites.iter().map(|b| (b.t, b.attacker, b.target, b.damage)).collect();
    assert_eq!(bites, vec![(3.0, 10, 0, 35.0), (4.0, 10, 11, 35.0)], "the bear's bite, not a player's Stab beside it");
}

fn effect(t: f64, name_id: u32) -> Pkt {
    let fx = rsf_proto::generated::global::EffectData { pooledstringid: name_id, ..Default::default() };
    pkt(t, Packet::Effect(Box::new(rsf_net::Effect(fx))))
}

#[test]
fn a_god_players_hit_in_an_explosions_frame_is_no_bite() {
    let packets = vec![
        ent(1.0, 10, BEAR, 0.0),
        rpc(7.0, 10, 100, Vec::new()),
        rpc(7.5, OWN, 103, Vec::new()),
        rpc(12.0, 10, 100, Vec::new()),
        effect(12.48, 104),
        rpc(12.5, OWN, 103, Vec::new()),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(OWN), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([
        (BEAR, "assets/rust.ai/agents/bear/bear.prefab".to_owned()),
        (100, "cl_playmontagedelayed".to_owned()),
        (103, "takedamagehit".to_owned()),
        (104, "assets/content/effects/explosions/explosion landmine.prefab".to_owned()),
    ]);
    let a = animals(&plan, &life, &names, &Evidence::default());
    let bites: Vec<(f64, u64)> = a.bites.iter().map(|b| (b.t, b.attacker)).collect();
    assert_eq!(bites, vec![(2.5, 10)]);
}

/// Three hits after a bear's montage: a bite, a car's repel hit (its impact sits at camper-v3's rounded-off
/// (0, 1.0000002, 0)), and both in one frame, the bite first.
#[test]
fn a_hit_with_an_impact_on_the_player_is_no_bite() {
    let impact = |t: f64| {
        let origin = Vector3 { x: 0.0, y: f32::from_bits(0x3f80_0002), z: 0.0 };
        let fx = rsf_proto::generated::global::EffectData { pooledstringid: 104, entity: NetworkableId(OWN), origin, ..Default::default() };
        pkt(t, Packet::Effect(Box::new(rsf_net::Effect(fx))))
    };
    let (montage, hit) = (|t: f64| rpc(t, 10, 100, Vec::new()), |t: f64| rpc(t, OWN, 103, Vec::new()));
    let packets = vec![
        ent(1.0, 10, BEAR, 0.0),
        montage(7.0),
        hit(7.5),
        montage(12.0),
        hit(12.5),
        impact(12.501),
        montage(15.0),
        hit(15.5),
        hit(15.501),
        impact(15.502),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(OWN), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([
        (BEAR, "assets/rust.ai/agents/bear/bear.prefab".to_owned()),
        (100, "cl_playmontagedelayed".to_owned()),
        (103, "takedamagehit".to_owned()),
        (104, "assets/bundled/prefabs/fx/impacts/blunt/flesh/fleshbloodimpact.prefab".to_owned()),
    ]);
    let a = animals(&plan, &life, &names, &Evidence::default());
    let bites: Vec<(f64, u64)> = a.bites.iter().map(|b| (b.t, b.attacker)).collect();
    assert_eq!(bites, vec![(2.5, 10), (10.5, 10)]);
}

/// A bear's montage and hit at 7.5 s, another client's `PlayerAttack` on the god player at 12.499 s with a montage before it.
#[test]
fn a_client_hit_on_a_god_player_is_no_bite() {
    let hit = PlayerAttack { attack: Some(Box::new(Attack { hit_id: NetworkableId(OWN), ..Default::default() })), ..Default::default() };
    let Ok(raw) = rsf_net::NetWriter::new(rsf_net::MessageType::RPCMessage).finish_proto(&hit) else { unreachable!() };
    let mut attack = rpc(12.499, 600, 105, raw[1..].to_vec());
    attack.dir = Direction::ClientToServer;
    let packets = vec![
        ent(1.0, 10, BEAR, 0.0),
        rpc(7.0, 10, 100, Vec::new()),
        rpc(7.5, OWN, 103, Vec::new()),
        rpc(12.0, 10, 100, Vec::new()),
        attack,
        rpc(12.5, OWN, 103, Vec::new()),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(OWN), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([
        (BEAR, "assets/rust.ai/agents/bear/bear.prefab".to_owned()),
        (100, "cl_playmontagedelayed".to_owned()),
        (103, "takedamagehit".to_owned()),
        (105, "playerattack".to_owned()),
    ]);
    let bites = |evidence: Evidence| {
        let a = animals(&plan, &life, &names, &evidence);
        a.bites.iter().map(|b| (b.t, b.attacker)).collect::<Vec<_>>()
    };
    assert_eq!(bites(Evidence::default()), vec![(2.5, 10), (7.5, 10)]);
    assert_eq!(bites(Evidence::new(false, &plan, &names)), vec![(2.5, 10)]);
    assert_eq!(bites(Evidence::new(true, &plan, &names)), vec![]);
}

/// accept-more-v6 160.69 s: a biter with no montage and no pose near the player, an `UpdateMetabolism` 34 ms before; `DoHitNotify` names it.
/// A bullet's names none.
#[test]
fn a_god_players_bite_takes_the_biter_its_hit_record_names() -> Result<(), serde_json::Error> {
    let record = |t: f64, kind: usize| {
        let mut amounts = vec!["0x00000000"; 28];
        amounts[kind] = "0x41400000";
        serde_json::from_value(serde_json::json!({
            "t": t, "seq": 1, "fn": "BaseCombatEntity.DoHitNotify", "ent": OWN, "v": { "info": { "Initiator": 10, "damageTypes": amounts } },
        }))
    };
    let recs = [record(7.499, super::BITE)?, record(9.499, 9)?];
    let packets = vec![ent(1.0, 10, BEAR, 40.0), rpc(7.466, OWN, 106, Vec::new()), rpc(7.5, OWN, 103, Vec::new()), rpc(9.5, OWN, 103, Vec::new())];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(OWN), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([
        (BEAR, "assets/rust.ai/agents/bear/bear.prefab".to_owned()),
        (103, "takedamagehit".to_owned()),
        (106, "updatemetabolism".to_owned()),
    ]);
    let a = animals(&plan, &life, &names, &Evidence::default().with_bites(crate::bite_evidence::bites(&recs)));
    assert_eq!(a.bites.iter().map(|b| (b.t, b.attacker)).collect::<Vec<_>>(), vec![(2.5, 10)]);
    Ok(())
}

#[test]
fn a_god_players_bite_skips_a_far_montage_for_a_wolf_in_reach() {
    let Ok(tick) = rsf_net::TickStream::default().encode(&rsf_proto::generated::global::PlayerTick {
        position: Vector3 { x: 101.0, y: 0.0, z: 0.0 },
        input_state: Some(Default::default()),
        model_state: Some(Default::default()),
        ..Default::default()
    }) else {
        unreachable!()
    };
    let mut own_tick = pkt(6.0, Packet::Tick(tick[1..].to_vec()));
    own_tick.dir = Direction::ClientToServer;
    let packets = vec![
        ent(1.0, 10, BEAR, 0.0),
        ent(1.0, 11, WOLF, 100.0),
        ent(1.0, 12, SQUIRREL, 101.0),
        own_tick,
        rpc(7.0, 10, 100, Vec::new()),
        rpc(7.5, OWN, 103, Vec::new()),
    ];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(OWN), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([
        (BEAR, "assets/rust.ai/agents/bear/bear.prefab".to_owned()),
        (WOLF, "assets/rust.ai/agents/wolf/wolf2.prefab".to_owned()),
        (SQUIRREL, "assets/rust.ai/agents/squirrel/squirrel.prefab".to_owned()),
        (100, "cl_playmontagedelayed".to_owned()),
        (103, "takedamagehit".to_owned()),
    ]);
    let a = animals(&plan, &life, &names, &Evidence::default());
    let bites: Vec<(f64, u64)> = a.bites.iter().map(|b| (b.t, b.attacker)).collect();
    assert_eq!(bites, vec![(2.5, 11)]);
}

/// accept-more-v5: a bear kept biting player 23867 after it left; its `DirectionalDamage` then goes to no connection.
#[test]
fn a_bitten_sleeper_is_named_by_its_player() {
    let mut unheard = rpc(8.0, OWN, 101, directional(0.5, 14, 35));
    unheard.unheard = true;
    let mut other = rpc(9.0, 600, 101, directional(0.5, 14, 35));
    other.unheard = true;
    let mut stab = rpc(9.5, OWN, 101, directional(0.5, 15, 25));
    stab.unheard = true;
    let packets = vec![ent(1.0, 10, BEAR, 0.0), unheard, other, stab];
    let plan = Plan {
        session: Session { conn: 0, start: 0.0, userid: 0, own_id: None, packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([(BEAR, "assets/rust.ai/agents/bear/bear.prefab".to_owned()), (101, "directionaldamage".to_owned())]);
    let mut bites = animals(&plan, &life, &names, &Evidence::default()).bites;
    crate::bite_evidence::name_sleepers(&mut bites, |id| (id == OWN).then_some(765));
    let bites: Vec<_> = bites.iter().map(|b| (b.t, b.attacker, b.target, b.userid, b.damage)).collect();
    assert_eq!(bites, vec![(3.0, 10, 0, 765, 35.0), (4.0, 10, 600, 0, 35.0)]);
}

/// clocks3-loot-w8: a wolf bites a player that joined 3 s ago, 2 s before the player's own session has the wolf.
#[test]
fn a_biter_only_others_have_seen_is_found() {
    let plan = |own_id, packets| Plan {
        session: Session { conn: 1, start: 100.0, userid: 1, own_id, packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([(BEAR, "assets/rust.ai/agents/bear/bear.prefab".to_owned()), (101, "directionaldamage".to_owned())]);
    let all = animals(&plan(None, vec![ent(6.0, 10, BEAR, 0.0), ent(6.0, 11, BEAR, 9.0)]), &life, &names, &Evidence::default()).pins;
    let evidence = Evidence::default().with_poses(105.0, &all);
    let packets = vec![rpc(8.0, OWN, 101, directional(0.5, 14, 35)), rpc(9.0, OWN, 101, directional(0.5, 11, 35))];
    let bites = animals(&plan(Some(OWN), packets), &life, &names, &evidence).bites;
    let bites: Vec<_> = bites.iter().map(|b| (b.t, b.attacker, b.damage)).collect();
    assert_eq!(bites, vec![(3.0, 10, 35.0)], "only a Bite proves an animal the session hasn't seen");
}

#[test]
fn a_snapshot_step_names_its_viewer_and_whether_it_was_cached() {
    let users = std::collections::HashMap::from([(7, 765)]);
    let mut p = ent(1.0, 10, BEAR, 0.0);
    p.conn = 7;
    let Some(Packet::Entities(mut e)) = p.packet().cloned() else { unreachable!() };
    let s = super::Step::snapshot(1.0, &e, &p, &users);
    assert_eq!(s.map(|s| (s.viewer, s.cached, s.group)), Some((765, false, Some(42))));
    e.num = rsf_net::UNORDERED;
    p.conn = 8;
    let s = super::Step::snapshot(1.0, &e, &p, &users);
    assert_eq!(s.map(|s| (s.viewer, s.cached)), Some((0, true)));
}

#[test]
fn a_mode0_destroy_pair_is_a_kill_and_a_single_one_a_leave() {
    let destroy = |t: f64, id: u64| pkt(t, Packet::EntityDestroy(Box::new(EntityDestroy { id, mode: DestroyMode::NONE })));
    let packets = vec![ent(1.0, 10, BEAR, 0.0), ent(1.0, 12, BEAR, 9.0), destroy(8.0, 12), destroy(10.0, 10), destroy(10.00001, 10)];
    let plan = Plan {
        session: Session { conn: 1, start: 0.0, userid: 1, own_id: Some(OWN), packets, notes: Vec::new() },
        ready: 0.0,
        join: Vec::new(),
        lives: Vec::new(),
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 5.0, end: 20.0, end_reason: "test", dead: false };
    let names = Names::from_pairs([(BEAR, "assets/rust.ai/agents/bear/bear.prefab".to_owned())]);
    let a = animals(&plan, &life, &names, &Evidence::default());
    let leaves = |uid: u64| a.pins.iter().find(|p| p.uid == uid).map(|p| p.leaves.clone());
    assert_eq!(leaves(12), Some(vec![3.0]), "one destroy: a group switch");
    assert_eq!(leaves(10), Some(Vec::new()), "Kill's TerminateOnClient + OnNetworkSubscribersLeave pair");
}

