//! Vanilla's mission valid states for the server's `rsf.pins` `missions`
//! (rsf_server::notify::missions): the providers (monument NPCs the server does not spawn), their
//! missions and whether each could be accepted — conversation data no dump carries and
//! `BaseMission.Server_UpdateMissionValidState`'s position and objective checks.

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::MissionAcceptStatesList;

use crate::plan::Plan;

/// `[provider net id, mission id, canAccept 0|1]` of the first `Client_ReceiveValidMissionStates`
/// in the capture, in vanilla's order (`server_missionInstanceValidStates`).
pub fn missions(plan: &Plan, names: &Names) -> Vec<[u64; 3]> {
    let server = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient);
    for p in server {
        let Some(Packet::RpcMessage(r)) = &p.packet else { continue };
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
