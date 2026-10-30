//! The clan protos (`ClanInfoExtensions`, `ClanInvitationExtensions`, …): a clan as `ClanInfo`,
//! invitations, the leaderboard, logs and score events, and `BuildActionResult`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{
    ClanActionResult, ClanInfo, ClanInfoInvite, ClanInfoMember, ClanInfoRole, ClanInvitations,
    ClanInvitationsInvitation, ClanLeaderboard, ClanLeaderboardEntry, ClanLog, ClanLogEntry, ClanScoreEvents,
    ClanScoreEventsEntry,
};

use super::ClanResult;
use super::backend::{Clan, Clans, LEADER_RANK, Role};
use crate::entity::player::Player;

/// `ServerPlayers.IsOnline`: a connected player with that SteamID.
fn is_online(world: &mut World, steam_id: u64) -> bool {
    let mut q = world.query::<&Player>();
    q.iter(world).any(|p| p.userid == steam_id && p.owner.is_some())
}

/// port: ClanInfoExtensions.ToProto(ClanRole) — a leader role reports every permission.
pub fn role_proto(r: &Role) -> ClanInfoRole {
    let all = r.rank == LEADER_RANK;
    ClanInfoRole {
        role_id: r.id,
        rank: r.rank,
        name: Some(r.name.clone()),
        can_set_motd: all || r.can_set_motd,
        can_set_logo: all || r.can_set_logo,
        can_invite: all || r.can_invite,
        can_kick: all || r.can_kick,
        can_promote: all || r.can_promote,
        can_demote: all || r.can_demote,
        can_set_player_notes: all || r.can_set_player_notes,
        can_access_logs: all || r.can_access_logs,
        can_access_score_events: all || r.can_access_score_events,
    }
}

/// port: ClanInfoExtensions.FromProto(ClanInfo.Role)
pub fn role_from_proto(p: &ClanInfoRole) -> Role {
    Role {
        id: p.role_id,
        rank: p.rank,
        name: p.name.clone().unwrap_or_default(),
        can_set_motd: p.can_set_motd,
        can_set_logo: p.can_set_logo,
        can_invite: p.can_invite,
        can_kick: p.can_kick,
        can_promote: p.can_promote,
        can_demote: p.can_demote,
        can_set_player_notes: p.can_set_player_notes,
        can_access_logs: p.can_access_logs,
        can_access_score_events: p.can_access_score_events,
    }
}

/// port: ClanInfoExtensions.ToProto(IClan)
pub fn clan_proto(world: &mut World, c: &Clan, max_members: i32) -> ClanInfo {
    let members = c
        .members
        .iter()
        .map(|m| ClanInfoMember {
            steam_id: m.steam_id,
            role_id: m.role_id,
            joined: m.joined,
            last_seen: m.last_seen,
            notes: m.notes.clone(),
            online: is_online(world, m.steam_id),
        })
        .collect();
    ClanInfo {
        clan_id: c.id,
        name: Some(c.name.clone()),
        created: c.created,
        creator: c.creator,
        motd: c.motd.clone(),
        motd_timestamp: c.motd_timestamp,
        motd_author: c.motd_author,
        logo: c.logo.clone(),
        color: c.color,
        max_member_count: max_members,
        score: c.score,
        roles: c.roles.iter().map(role_proto).collect(),
        members,
        invites: c
            .invites
            .iter()
            .map(|i| ClanInfoInvite { steam_id: i.steam_id, recruiter: i.recruiter, timestamp: i.timestamp })
            .collect(),
    }
}

/// port: ClanManager.BuildActionResult — with the clan (its logo only when asked) when given.
pub fn action_result(world: &mut World, request: i32, result: ClanResult, clan: Option<Clan>, logo: bool) -> ClanActionResult {
    let max = world.get_resource::<Clans>().map_or(0, |c| c.max_members);
    let info = clan.map(|c| {
        let mut info = clan_proto(world, &c, max);
        if !logo {
            info.logo = None;
        }
        Box::new(info)
    });
    ClanActionResult { request_id: request, result: result as i32, has_clan_info: info.is_some(), clan_info: info }
}

/// port: ClanInvitationExtensions.ToProto — `steam_id`'s invitations by time.
pub fn invitations(clans: &Clans, steam_id: u64) -> ClanInvitations {
    let mut list: Vec<ClanInvitationsInvitation> = clans
        .clans
        .values()
        .flat_map(|c| {
            c.invites.iter().filter(|i| i.steam_id == steam_id).map(|i| ClanInvitationsInvitation {
                clan_id: c.id,
                recruiter: i.recruiter,
                timestamp: i.timestamp,
            })
        })
        .collect();
    list.sort_by_key(|i| i.timestamp);
    ClanInvitations { invitations: list }
}

/// port: LocalClanDatabase.ListTopClans(100) — by score.
pub fn top_clans(clans: &Clans) -> Vec<(i64, String, i64)> {
    let mut top: Vec<(i64, String, i64)> = clans.clans.values().map(|c| (c.id, c.name.clone(), c.score)).collect();
    top.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    top.truncate(100);
    top
}

pub fn leaderboard(top: &[(i64, String, i64)]) -> ClanLeaderboard {
    let entries = top
        .iter()
        .map(|(id, name, score)| ClanLeaderboardEntry { clan_id: *id, name: Some(name.clone()), score: *score })
        .collect();
    ClanLeaderboard { entries }
}

/// port: LocalClanDatabase.ReadLogs(100) → ClanLogExtensions.ToProto — newest first.
pub fn logs(c: &Clan) -> ClanLog {
    let arg = |a: &[String], i: usize| a.get(i).cloned();
    let log_entries = c
        .logs
        .iter()
        .rev()
        .take(100)
        .map(|l| ClanLogEntry {
            timestamp: l.timestamp,
            event_key: Some(l.event.clone()),
            arg1: arg(&l.args, 0),
            arg2: arg(&l.args, 1),
            arg3: arg(&l.args, 2),
            arg4: arg(&l.args, 3),
        })
        .collect();
    ClanLog { clan_id: c.id, log_entries }
}

/// port: LocalClanDatabase.ReadScoreEvents(100) → ClanScoreEventsExtensions.ToProto.
pub fn score_events(c: &Clan) -> ClanScoreEvents {
    let score_events = c
        .score_events
        .iter()
        .rev()
        .take(100)
        .map(|e| ClanScoreEventsEntry {
            timestamp: e.timestamp,
            r#type: e.kind,
            score: e.score,
            multiplier: e.multiplier,
            steam_id: e.steam_id,
            other_steam_id: e.other_steam_id.unwrap_or(0),
            other_clan_id: e.other_clan_id.unwrap_or(0),
            arg1: e.arg1.clone(),
            arg2: e.arg2.clone(),
        })
        .collect();
    ClanScoreEvents { clan_id: c.id, score_events }
}
