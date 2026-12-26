//! Console variables (`conn::convars`) and mission valid states (`notify::missions`).

use std::time::Duration;

use rsf_proto::generated::protobuf::MissionAcceptStatesList;
use rsf_proto::{Limits, Message};

use super::admin_give::admin;
use super::craft_fixture::{crafter, replies};
use super::harness::{A_ID, packets};
use crate::conn::convars::ConsoleVars;
use crate::entity::player::{Player, flags};
use crate::entity::{NetId, NetIndex};
use crate::notify::missions::{Missions, player_requested_update};
use rsf_net::Packet;

const VARS: &str = r#"[
 {"fullName":"server.itemdespawn_quick","current":"30","type":"Single","flags":["ServerAdmin"],"variable":true},
 {"fullName":"relay.secret","current":"x","type":"String","flags":["ServerAdmin","RconOnly"],"variable":true},
 {"fullName":"global.kick","current":null,"type":"command","flags":["ServerAdmin"],"variable":false}]"#;

#[test]
fn an_admin_queries_and_sets_a_variable_with_vanilla_reply_lines() {
    let mut c = admin();
    c.h.sim.world_mut().insert_resource(ConsoleVars::from_json(VARS).unwrap());
    assert_eq!(replies(&c.console("server.itemdespawn_quick")), [r#"server.itemdespawn_quick: "30""#]);
    assert_eq!(replies(&c.console("server.itemdespawn_quick 12.50")), [r#"server.itemdespawn_quick: "12.5""#]);
    assert_eq!(replies(&c.console("SERVER.ITEMDESPAWN_QUICK")), [r#"server.itemdespawn_quick: "12.5""#]);
    assert!(replies(&c.console("relay.secret")).is_empty(), "RconOnly is not for connections");
    assert_eq!(replies(&c.console("kick")), ["Player not found"], "a command (admin::kick), not a variable");
}

#[test]
fn a_non_admin_gets_no_variable_reply() {
    let mut c = crafter();
    c.h.sim.world_mut().insert_resource(ConsoleVars::from_json(VARS).unwrap());
    assert!(replies(&c.console("server.itemdespawn_quick")).is_empty());
}

fn states(out: &[crate::net::NetCommand]) -> Vec<Vec<(u64, u32, bool)>> {
    packets(out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.entity == A_ID => MissionAcceptStatesList::decode(&r.args, Limits::NONE).ok(),
            _ => None,
        })
        .filter(|l| !l.mission_accept_states.is_empty())
        .map(|l| l.mission_accept_states.iter().map(|s| (s.provider_net_id.0, s.mission_id, s.can_accept)).collect())
        .collect()
}

/// Vanilla's queue took 0.8 s of frames over its 0.1 ms budget, and the player woke meanwhile
/// (benches r3); an answer at once later tells of a queue that ended with nobody awake.
#[test]
fn a_replayed_mission_queue_ends_when_vanillas_did() {
    let join = |pins: serde_json::Value| {
        let mut c = crafter();
        let w = c.h.sim.world_mut();
        w.insert_resource(Missions::from_pins(&[[1160, 7, 1]]).unwrap());
        let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
        let userid = w.get::<Player>(p).unwrap().userid.to_string();
        let of = |v: &serde_json::Value| serde_json::json!({ (userid.as_str()): v });
        let mut all = crate::gather::pins::SpawnPins::default();
        all.notify = serde_json::from_value(serde_json::json!({
            "mission_sends_by_user": of(&pins["sends"]), "mission_at_once_by_user": of(&pins["at_once"]),
        }))
        .unwrap();
        w.insert_resource(all);
        w.insert_resource(crate::populate::pinned::Delayed::default());
        crate::populate::pinned::start_clock(w);
        w.get_mut::<Player>(p).unwrap().flags |= flags::SLEEPING;
        player_requested_update(w, p);
        assert!(states(&c.h.advance(Duration::from_millis(600))).is_empty(), "asleep, the queue runs");
        c.h.sim.world_mut().get_mut::<Player>(p).unwrap().flags &= !flags::SLEEPING;
        assert!(states(&c.h.advance(Duration::from_millis(100))).is_empty(), "awake, the queue runs or ended unheard");
        states(&c.h.advance(Duration::from_millis(200))).len()
    };
    assert_eq!(join(serde_json::json!({ "sends": [0.8], "at_once": [] })), 1);
    assert_eq!(join(serde_json::json!({ "sends": [0.8], "at_once": [0.8] })), 0, "no request here, so no answer");
}

/// Vanilla sent an awake player nothing but the answer to its second request (shelter-spawn-r46):
/// its queue ended unheard. A finish just before ours started its queue is still that queue's
/// (antihack3-utf8tp-s8).
#[test]
fn a_replayed_mission_queue_sends_only_what_vanilla_sent() {
    let requested = |send: f64, at_once: &[f64]| {
        let mut c = crafter();
        let w = c.h.sim.world_mut();
        w.insert_resource(Missions::from_pins(&[[1160, 7, 1]]).unwrap());
        let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
        let userid = w.get::<Player>(p).unwrap().userid.to_string();
        let mut all = crate::gather::pins::SpawnPins::default();
        all.notify = serde_json::from_value(serde_json::json!({
            "mission_sends_by_user": { (userid.as_str()): [send] }, "mission_at_once_by_user": { (userid.as_str()): at_once },
        }))
        .unwrap();
        w.insert_resource(all);
        w.insert_resource(crate::populate::pinned::Delayed::default());
        crate::populate::pinned::start_clock(w);
        player_requested_update(w, p);
        let first = states(&c.h.advance(Duration::from_millis(500))).len();
        player_requested_update(c.h.sim.world_mut(), p);
        (first, states(&c.h.advance(Duration::from_millis(200))).len())
    };
    assert_eq!(requested(0.5, &[0.5]), (0, 1), "unheard, then the answer at once");
    assert_eq!(requested(-0.004, &[]), (1, 1), "heard, then the answer at once");
}

/// The first request starts the queue (answered a frame later, to an awake player); another
/// within the cooldown is answered at once; a player asleep when the queue ends gets nothing.
#[test]
fn mission_states_follow_the_work_queue_and_its_cooldown() {
    let mut c = crafter();
    let w = c.h.sim.world_mut();
    w.insert_resource(Missions::from_pins(&[[1160, 7, 1], [1160, 8, 0]]).unwrap());
    let p = w.resource::<NetIndex>().0[&NetId(A_ID)];
    player_requested_update(w, p);
    let out = c.h.advance(Duration::from_millis(10));
    assert_eq!(states(&out), [vec![(1160, 7, true), (1160, 8, false)]]);
    let w = c.h.sim.world_mut();
    player_requested_update(w, p);
    let out = c.h.advance(Duration::from_millis(10));
    assert_eq!(states(&out).len(), 1, "inside the cooldown: at once");
    c.h.advance(Duration::from_secs(4));
    let w = c.h.sim.world_mut();
    w.get_mut::<Player>(p).unwrap().flags |= flags::SLEEPING;
    player_requested_update(w, p);
    assert!(states(&c.h.advance(Duration::from_millis(10))).is_empty(), "asleep at completion");
}
