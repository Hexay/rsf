//! Vanilla's mission valid states for the server's `rsf.pins` `missions`
//! (rsf_server::notify::missions): the providers (monument NPCs the server does not spawn), their
//! missions and whether each could be accepted — conversation data no dump carries and
//! `BaseMission.Server_UpdateMissionValidState`'s position and objective checks.

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::MissionAcceptStatesList;

use crate::group::Member;
use crate::plan::Plan;

/// `[provider net id, mission id, canAccept 0|1]` of the first `Client_ReceiveValidMissionStates`
/// in the capture, in vanilla's order (`server_missionInstanceValidStates`).
pub fn missions(plan: &Plan, names: &Names) -> Vec<[u64; 3]> {
    let server = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient);
    for p in server {
        let Some(Packet::RpcMessage(r)) = p.packet()else { continue };
        if names.get(r.name_id) != "client_receivevalidmissionstates" {
            continue;
        }
        let Ok(list) = NetReader::new(&r.args).proto::<MissionAcceptStatesList>(Limits::rpc()) else {
            continue;
        };
        return list
            .mission_accept_states
            .iter()
            .map(|s| [s.provider_net_id.0, u64::from(s.mission_id), u64::from(s.can_accept)])
            .collect();
    }
    Vec::new()
}

/// `BaseMission.missionValidStateWorkQueueCooldown`.
const QUEUE_COOLDOWN: f64 = 3.0;

fn rpc_times(plan: &Plan, names: &Names, dir: Direction, name: &str) -> Vec<f64> {
    plan.session
        .packets
        .iter()
        .filter(|p| p.dir == dir)
        .filter(|p| matches!(p.packet(), Some(Packet::RpcMessage(r)) if names.get(r.name_id) == name))
        .map(|p| p.t)
        .collect()
}

/// The member's `PlayerRequestedValidStatesUpdate` calls, unix: each FinishLoading (EnterGame) and
/// each `Server_RequestValidMissionsUpdate`.
fn requests(m: &Member, names: &Names) -> Vec<f64> {
    let mut at = rpc_times(&m.plan, names, Direction::ServerToClient, "finishloading");
    at.extend(rpc_times(&m.plan, names, Direction::ClientToServer, "server_requestvalidmissionsupdate"));
    at.into_iter().map(|t| m.unix(t)).collect()
}

/// Everyone's requests that started the work queue they share.
pub fn queue_starts(members: &[Member], names: &Names) -> Vec<f64> {
    starts(members.iter().flat_map(|m| requests(m, names)).collect())
}

/// Those over the cooldown after the start before (`PlayerRequestedValidStatesUpdate`).
fn starts(mut requests: Vec<f64>) -> Vec<f64> {
    requests.sort_by(f64::total_cmp);
    let mut last = f64::NEG_INFINITY;
    requests.retain(|&r| {
        let starts = r - last > QUEUE_COOLDOWN;
        if starts {
            last = r;
        }
        starts
    });
    requests
}

/// Seconds after the life's FinishLoading of each `Client_ReceiveValidMissionStates` to the
/// player (`BaseMission`'s work queue finishes when its CPU budget allows), and whether it answers
/// a request at once, its queue done: beside one that is none of `queue_starts`, whose answer is
/// the queue's finish however fast.
pub fn mission_sends(m: &Member, queue_starts: &[f64], names: &Names) -> Vec<(f64, bool)> {
    let mut answered = requests(m, names);
    answered.retain(|r| !queue_starts.contains(r));
    rpc_times(&m.plan, names, Direction::ServerToClient, "client_receivevalidmissionstates")
        .into_iter()
        .filter(|&t| t >= m.life.finish_loading && t < m.life.end)
        .map(|t| (t - m.life.finish_loading, answered.iter().any(|&r| (m.unix(t) - r).abs() <= 0.01)))
        .collect()
}

/// Unix times of the capture's `CLIENT_RecieveLocalRelationships` runs (one per frame): vanilla's
/// 5 s `RelationshipManager.SendRelationships` invoke (`rsf_server::notify::contacts`), which
/// server hitches delay.
pub fn contacts_sends(plan: &Plan, names: &Names) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    let sends = plan.session.packets.iter().filter(|p| {
        p.dir == Direction::ServerToClient
            && matches!(p.packet(), Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "client_recievelocalrelationships")
    });
    for p in sends {
        let t = plan.session.start + p.t;
        if out.last().is_none_or(|&l| t - l > 0.1) {
            out.push(t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// antihack3-utf8tp-s8: 41.916 starts the queue (its answer 9 ms later is the finish), 87.542 and
    /// 87.612 fall in the cooldown of 84.614.
    #[test]
    fn a_request_starts_the_queue_only_after_the_cooldown() {
        let requests = vec![87.612, 37.598, 35.912, 41.916, 84.614, 87.542, 90.044];
        assert_eq!(super::starts(requests), [35.912, 41.916, 84.614, 90.044]);
    }
}
