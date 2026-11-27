//! Vanilla's team traffic for the server's `rsf.pins` (rsf_server::teams): the team ids it used
//! (its id counter lives in relationship.289.db, not the save) and when each player heard
//! `CLIENT_ReceiveTeamInfo` (the `TeamUpdate` invoke's period is randomized per run).

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PlayerTeam;

use crate::plan::{Life, Plan};

/// Every team id in the capture's `CLIENT_ReceiveTeamInfo` and `CLIENT_PendingInvite`, ascending.
pub fn team_ids(plan: &Plan, names: &Names) -> Vec<u64> {
    let mut ids: Vec<u64> = plan
        .session
        .packets
        .iter()
        .filter(|p| p.dir == Direction::ServerToClient)
        .filter_map(|p| match p.packet(){
            Some(Packet::RpcMessage(r)) => match names.get(r.name_id).as_str() {
                "client_receiveteaminfo" => NetReader::new(&r.args).proto::<PlayerTeam>(Limits::rpc()).ok().map(|t| t.team_id),
                "client_pendinginvite" => pending_team(&r.args),
                _ => None,
            },
            _ => None,
        })
        .filter(|&id| id != 0)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// `CLIENT_PendingInvite(string leaderName, ulong leaderID, ulong teamID)`'s team.
fn pending_team(args: &[u8]) -> Option<u64> {
    let len = u32::from_le_bytes(args.get(..4)?.try_into().ok()?) as usize;
    let at = 4 + len + 8;
    Some(u64::from_le_bytes(args.get(at..at + 8)?.try_into().ok()?))
}

/// Seconds after the life's FinishLoading of each `CLIENT_ReceiveTeamInfo` to the player.
pub fn team_updates(plan: &Plan, life: &Life, names: &Names) -> Vec<f64> {
    let own = plan.session.own_id;
    plan.session
        .packets
        .iter()
        .filter(|p| p.dir == Direction::ServerToClient && p.t >= life.finish_loading && p.t < life.end)
        .filter(|p| {
            matches!(p.packet(), Some(Packet::RpcMessage(r))
                if Some(r.entity) == own && names.get(r.name_id) == "client_receiveteaminfo")
        })
        .map(|p| p.t - life.finish_loading)
        .collect()
}
