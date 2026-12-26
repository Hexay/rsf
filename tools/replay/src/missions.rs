//! Vanilla's mission valid states for the server's `rsf.pins` `missions`
//! (rsf_server::notify::missions): the providers (monument NPCs the server does not spawn), their
//! missions and whether each could be accepted — conversation data no dump carries and
//! `BaseMission.Server_UpdateMissionValidState`'s position and objective checks.

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::MissionAcceptStatesList;

use crate::plan::{Life, Plan};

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

/// Seconds after the life's FinishLoading of each `Client_ReceiveValidMissionStates` to the
/// player (`BaseMission`'s work queue finishes when its CPU budget allows), and whether it went
/// out with a FinishLoading or the player's `Server_RequestValidMissionsUpdate`:
/// `PlayerRequestedValidStatesUpdate` answering at once, its queue done.
pub fn mission_sends(plan: &Plan, life: &Life, names: &Names) -> Vec<(f64, bool)> {
    let rpc_times = |dir: Direction, name: &str| -> Vec<f64> {
        plan.session
            .packets
            .iter()
            .filter(|p| p.dir == dir)
            .filter(|p| matches!(p.packet(), Some(Packet::RpcMessage(r)) if names.get(r.name_id) == name))
            .map(|p| p.t)
            .collect()
    };
    let mut requests = rpc_times(Direction::ServerToClient, "finishloading");
    requests.extend(rpc_times(Direction::ClientToServer, "server_requestvalidmissionsupdate"));
    rpc_times(Direction::ServerToClient, "client_receivevalidmissionstates")
        .into_iter()
        .filter(|&t| t >= life.finish_loading && t < life.end)
        .map(|t| (t - life.finish_loading, requests.iter().any(|&r| (t - r).abs() <= 0.01)))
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
