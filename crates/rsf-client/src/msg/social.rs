//! RPCs about other people and the map: team, relationships, clan, markers, missions.

use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{
    ClanActionResult, ClanInvitations, ClanLeaderboard, ClanLog, ClanScoreEvents, MapNote, MapNoteList,
    MissionAcceptStatesList, PlayerTeam, RelationshipManagerPlayerRelationships, SpectateTeamInfo,
};

use super::RpcDef;

#[derive(Debug, Clone, PartialEq)]
pub enum SocialEvent {
    Team(Box<PlayerTeam>),
    TeamCleared,
    /// All empty = the pending invite was withdrawn.
    TeamInvite { leader_name: String, leader: u64, team: u64 },
    SpectateTeam(Box<SpectateTeamInfo>),
    Relationships(Box<RelationshipManagerPlayerRelationships>),
    /// The player's own map notes, replacing the list.
    Markers(Box<MapNoteList>),
    Pings(Box<MapNoteList>),
    DeathMarker(Box<MapNote>),
    /// Missions the player may currently accept, from anyone.
    ValidMissions(Box<MissionAcceptStatesList>),
    /// The same for the provider the player talks to.
    ProviderMissions(Box<MissionAcceptStatesList>),
    MissionComplete(u32),
    MissionFailed { mission: u32, reason: i32 },
    /// Re-request the clan: membership or its data changed.
    ClanChanged,
    ClanInvitation(i64),
    ClanInvitations(Box<ClanInvitations>),
    ClanActionResult(Box<ClanActionResult>),
    ClanLogs(Box<ClanLog>),
    ClanLeaderboard(Box<ClanLeaderboard>),
    ClanScoreEvents(Box<ClanScoreEvents>),
    /// `color`: rgba.
    ClanMetadata { clan: i64, name: String, members: i32, color: [u8; 4] },
}

pub(super) const RPCS: &[RpcDef] = &[
    rpc!("CLIENT_ReceiveTeamInfo", "BasePlayer.TeamUpdate", proto SocialEvent::Team),
    rpc!("CLIENT_ClearTeam", "BasePlayer.ClearTeam", SocialEvent::TeamCleared),
    rpc!("CLIENT_PendingInvite", "RelationshipManager/PlayerTeam.SendInvite", |r| SocialEvent::TeamInvite {
        leader_name: r.string()?,
        leader: r.u64()?,
        team: r.u64()?,
    }),
    rpc!("ReceiveSpectateTeamInfo", "BasePlayer.Tick_Spectator", proto SocialEvent::SpectateTeam),
    rpc!("CLIENT_RecieveLocalRelationships", "RelationshipManager.SendRelationshipsFor", proto SocialEvent::Relationships),
    rpc!("Client_ReceiveMarkers", "BasePlayer.SendMarkersToClient", proto SocialEvent::Markers),
    rpc!("Client_ReceivePings", "BasePlayer.SendPingsToClient", proto SocialEvent::Pings),
    rpc!("Client_AddNewDeathMarker", "BasePlayer.Server_LogDeathMarker", proto SocialEvent::DeathMarker),
    rpc!("Client_ReceiveValidMissionStates", "BasePlayer.Server_SendValidMissionStates", proto SocialEvent::ValidMissions),
    rpc!(
        "Client_ReceiveMissionStatesForProvider",
        "BasePlayer.Server_SendCanAcceptMissionsFromProvider",
        proto SocialEvent::ProviderMissions
    ),
    rpc!("Client_MissionComplete", "BaseMission.MissionComplete", |r| SocialEvent::MissionComplete(r.u32()?)),
    rpc!("Client_ReceiveMissionFailed", "BasePlayer.Server_SendMissionFailed", |r| SocialEvent::MissionFailed {
        mission: r.u32()?,
        reason: r.i32()?,
    }),
    rpc!("Client_CurrentClanChanged", "ClanManager.OnClanChanged", SocialEvent::ClanChanged),
    rpc!("Client_ReceiveClanInvitation", "ClanManager.SendClanInvitation", |r| SocialEvent::ClanInvitation(r.i64()?)),
    rpc!("Client_ReceiveClanInvitations", "ClanManager.Server_GetInvitations", proto SocialEvent::ClanInvitations),
    rpc!("Client_ReceiveActionResult", "ClanManager.CheckClanResult", proto SocialEvent::ClanActionResult),
    rpc!("Client_ReceiveClanLogs", "ClanManager.Server_GetLogs", proto SocialEvent::ClanLogs),
    rpc!("Client_ReceiveClanLeaderboard", "ClanManager.Server_GetLeaderboard", proto SocialEvent::ClanLeaderboard),
    rpc!("Client_ReceiveClanScoreEvents", "ClanManager.Server_GetScoreEvents", proto SocialEvent::ClanScoreEvents),
    rpc!("Client_GetClanMetadataResponse", "ClanManager.Server_GetClanMetadata", |r| SocialEvent::ClanMetadata {
        clan: r.i64()?,
        name: r.string()?,
        members: r.i32()?,
        color: [r.u8()?, r.u8()?, r.u8()?, r.u8()?],
    }),
];
