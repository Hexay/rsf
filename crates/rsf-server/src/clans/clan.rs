//! port: LocalClan (Rust.Clans.Local) — one clan's cached rows, refreshed per `ClanDataSource`
//! after each change (and all of it every 30 s on `Server_GetClan`), and the permission checks.

use rsf_proto::generated::protobuf::{ClanInfo, ClanInfoInvite, ClanInfoMember, ClanInfoRole};

use super::db::{Db, DbResult};
use super::model::{ClanData, Invite, LEADER_RANK, Member, Role, source};

/// `RefreshIfStale`'s age, seconds.
const STALE: f32 = 30.0;

#[derive(Debug, Clone, Default)]
pub struct Clan {
    pub clan_id: i64,
    pub data: ClanData,
    pub roles: Vec<Role>,
    pub members: Vec<Member>,
    pub invites: Vec<Invite>,
    /// `_sinceLastRefresh` was reset at this sim second.
    pub refreshed: f32,
}

impl Clan {
    /// port: LocalClan.Refresh — `false` when the clan, its roles or its members are gone.
    #[crate::probe::hit]
    pub fn refresh(&mut self, db: &Db, sources: u32) -> DbResult<bool> {
        use source::*;
        if sources & (BASIC | MOTD | LOGO) != 0 {
            let Some(d) = db.read_clan(self.clan_id)? else {
                return Ok(false);
            };
            self.data = d;
        }
        if sources & SCORE != 0 {
            self.data.score = db.read_clan_score(self.clan_id)?;
        }
        if sources & ROLES != 0 {
            let roles = db.list_roles(self.clan_id)?;
            if roles.is_empty() {
                return Ok(false);
            }
            self.roles = roles;
        }
        if sources & MEMBERS != 0 {
            let members = db.list_members(self.clan_id)?;
            if members.is_empty() {
                return Ok(false);
            }
            self.members = members;
        }
        if sources & INVITES != 0 {
            self.invites = db.list_invites(self.clan_id)?;
        }
        Ok(true)
    }

    /// port: LocalClan.RefreshIfStale
    #[crate::probe::hit]
    pub fn refresh_if_stale(&mut self, db: &Db, now: f32) -> DbResult<()> {
        if now - self.refreshed > STALE {
            self.refreshed = now;
            self.refresh(db, source::ALL)?;
        }
        Ok(())
    }

    pub fn member(&self, steam_id: u64) -> Option<&Member> {
        self.members.iter().find(|m| m.steam_id == steam_id)
    }

    pub fn role(&self, role_id: i32) -> Option<&Role> {
        self.roles.iter().find(|r| r.role_id == role_id)
    }

    /// port: LocalClan.CheckRole — a leader passes every test.
    #[crate::probe::hit]
    pub fn check_role(&self, steam_id: u64, test: impl Fn(&Role) -> bool) -> bool {
        let Some(role) = self.member(steam_id).and_then(|m| self.role(m.role_id)) else {
            return false;
        };
        role.rank == LEADER_RANK || test(role)
    }

    /// port: LocalClan.TryGetRank
    #[crate::probe::hit]
    pub fn rank(&self, steam_id: u64) -> Option<i32> {
        self.member(steam_id).and_then(|m| self.role(m.role_id)).map(|r| r.rank)
    }

    pub fn is_leader(&self, steam_id: u64) -> bool {
        self.rank(steam_id) == Some(LEADER_RANK)
    }

    /// port: LocalClan.OtherLeaderCount
    #[crate::probe::hit]
    pub fn other_leader_count(&self, exclude: u64) -> usize {
        self.members.iter().filter(|m| m.steam_id != exclude && self.is_leader(m.steam_id)).count()
    }

    /// port: ClanInfoExtensions.ToProto(IClan) — `online` per member from `is_online`.
    #[crate::probe::hit]
    pub fn to_proto(&self, max_member_count: i32, is_online: impl Fn(u64) -> bool) -> ClanInfo {
        let d = &self.data;
        ClanInfo {
            clan_id: self.clan_id,
            name: Some(d.name.clone()),
            created: d.created,
            creator: d.creator,
            motd: d.motd.clone(),
            motd_timestamp: d.motd_timestamp,
            motd_author: d.motd_author,
            logo: d.logo.clone(),
            color: d.color,
            max_member_count,
            score: d.score,
            roles: self.roles.iter().map(role_proto).collect(),
            members: self
                .members
                .iter()
                .map(|m| ClanInfoMember {
                    steam_id: m.steam_id,
                    role_id: m.role_id,
                    joined: m.joined,
                    last_seen: m.last_seen,
                    notes: m.notes.clone(),
                    online: is_online(m.steam_id),
                })
                .collect(),
            invites: self
                .invites
                .iter()
                .map(|i| ClanInfoInvite { steam_id: i.steam_id, recruiter: i.recruiter, timestamp: i.timestamp })
                .collect(),
        }
    }
}

/// port: ClanInfoExtensions.ToProto(ClanRole) — the leader role reports every permission.
#[crate::probe::hit]
fn role_proto(r: &Role) -> ClanInfoRole {
    let l = r.rank == LEADER_RANK;
    ClanInfoRole {
        role_id: r.role_id,
        rank: r.rank,
        name: Some(r.name.clone()),
        can_set_motd: l || r.can_set_motd,
        can_set_logo: l || r.can_set_logo,
        can_invite: l || r.can_invite,
        can_kick: l || r.can_kick,
        can_promote: l || r.can_promote,
        can_demote: l || r.can_demote,
        can_set_player_notes: l || r.can_set_player_notes,
        can_access_logs: l || r.can_access_logs,
        can_access_score_events: l || r.can_access_score_events,
    }
}

/// port: ClanInfoExtensions.FromProto(ClanInfo.Role)
#[crate::probe::hit]
pub fn role_from_proto(p: &ClanInfoRole) -> Role {
    Role {
        role_id: p.role_id,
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
