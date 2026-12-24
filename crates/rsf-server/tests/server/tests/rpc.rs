//! Client→server RPCs of a real client's join (out/capdiff/realclient.jsonl).

use std::time::Duration;

use rsf_net::{Packet, Payload, RpcMessage};

use super::harness::*;
use crate::entity::rpc::{CLIENT_RECEIVE_MARKERS, ON_RESPAWN_INFORMATION};
use crate::entity::rpc_server::ids;

fn rpc(entity: u64, name_id: u32, args: Vec<u8>) -> Vec<u8> {
    RpcMessage {
        entity,
        name_id,
        args,
    }
    .encode()
    .unwrap()
}

fn rpcs_to(out: &[crate::net::NetCommand], conn: u64) -> Vec<(u32, Vec<u8>)> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) => Some((r.name_id, r.args)),
            _ => None,
        })
        .collect()
}

#[test]
fn join_requests_are_answered_like_vanilla() {
    let mut h = Harness::new();
    h.join(1, 7);
    let out = h.send(1, rpc(A_ID, ids::SERVER_REQUEST_MARKERS, Vec::new()));
    assert_eq!(rpcs_to(&out, 1), [(CLIENT_RECEIVE_MARKERS, Vec::new())]);
    let out = h.send(1, rpc(A_ID, ids::REQUEST_RESPAWN_INFORMATION, Vec::new()));
    assert_eq!(rpcs_to(&out, 1), [(ON_RESPAWN_INFORMATION, Vec::new())]);
    for (id, args) in [
        (ids::CLIENT_LOADING_COMPLETE, Vec::new()),
        (ids::ON_PLAYER_LANDED, (-3.5f32).to_le_bytes().to_vec()),
        (643_458_331, vec![1, 2, 3]),
        (4_088_326_849, Vec::new()),
    ] {
        let out = h.send(1, rpc(A_ID, id, args));
        assert!(
            kicked(&out, 1).is_none() && rpcs_to(&out, 1).is_empty(),
            "{id}"
        );
    }
}

#[test]
fn calls_per_second_drops_the_excess() {
    let mut h = Harness::new();
    h.join(1, 7);
    let ask = || rpc(A_ID, ids::REQUEST_RESPAWN_INFORMATION, Vec::new());
    assert_eq!(rpcs_to(&h.send(1, ask()), 1).len(), 1);
    assert!(
        rpcs_to(&h.send(1, ask()), 1).is_empty(),
        "CallsPerSecond(1)"
    );
    h.now += Duration::from_secs(3);
    let out = rpcs_to(&h.send(1, ask()), 1);
    // The step also runs the Network schedule: UpdateMetabolism goes out too.
    assert_eq!(out.iter().filter(|r| r.0 == ON_RESPAWN_INFORMATION).count(), 1);
}

/// `TryIncrement` passes a new key's first call uncounted, so a limit of n lets n + 1 through in one frame.
#[test]
fn a_rejoin_starts_a_fresh_rpc_history() {
    let mut h = Harness::new();
    let mut burst = |conn, t| {
        h.now = Duration::from_secs(t);
        h.join(conn, 7);
        let p = super::damage_fixture::player(&h, conn);
        let w = h.sim.world_mut();
        let passed = (0..6).filter(|_| crate::entity::rpc_server::calls_per_second(w, p, 0x7300_00ff, 3)).count();
        h.now += Duration::from_secs(5);
        h.disconnect(conn);
        (p, passed)
    };
    let first = burst(1, 20);
    assert_eq!(first.1, 4);
    assert_eq!(burst(2, 60), first, "the same sleeper, counted afresh");
}

#[test]
fn loot_countdowns_answer_admins_only() {
    let mut h = Harness::new();
    h.join(1, 7);
    let ask = || {
        let mut a = 1u16.to_le_bytes().to_vec();
        a.extend_from_slice(&99_999u64.to_le_bytes());
        rpc(A_ID, ids::SERVER_REQUEST_LOOT_COUNTDOWNS, a)
    };
    assert!(rpcs_to(&h.send(1, ask()), 1).is_empty(), "not an admin");
    let w = h.sim.world_mut();
    let e = w.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
    w.get_mut::<crate::entity::player::Player>(e).unwrap().flags |= crate::entity::player::flags::IS_ADMIN;
    h.now += Duration::from_secs(3);
    let out = rpcs_to(&h.send(1, ask()), 1);
    assert!(out.contains(&(1_384_817_453, 0u16.to_le_bytes().to_vec())), "no loot container among the ids: {out:?}");
}

#[test]
fn rpcs_to_unknown_or_foreign_entities_are_dropped_and_bad_args_kick() {
    let mut h = Harness::new();
    h.join(1, 7);
    h.join(2, 8);
    let out = h.send(1, rpc(99_999, ids::REQUEST_RESPAWN_INFORMATION, Vec::new()));
    assert!(rpcs_to(&out, 1).is_empty() && kicked(&out, 1).is_none());
    let out = h.send(1, rpc(B_ID, ids::REQUEST_RESPAWN_INFORMATION, Vec::new()));
    assert!(
        rpcs_to(&out, 1).is_empty() && rpcs_to(&out, 2).is_empty(),
        "FromOwner"
    );
    let out = h.send(1, rpc(A_ID, ids::ON_PLAYER_LANDED, vec![1]));
    assert_eq!(
        kicked(&out, 1).as_deref(),
        Some("RPC Error in OnPlayerLanded")
    );
}
