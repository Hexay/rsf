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
