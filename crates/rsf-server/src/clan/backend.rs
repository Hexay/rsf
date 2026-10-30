//! The local clan backend's data and membership operations (`LocalClanBackend`, `LocalClan`,
//! `LocalClanDatabase`'s SQL in memory): clans, roles, members, invites, logs and score events.
//! Role, profile and score operations are `roles`. Each operation returns vanilla's
//! `ClanResult`; changes are queued for `changes` like the backend's change sink.

use std::collections::BTreeMap;

use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

use super::ClanResult;
use super::changes::Event;

/// `ClanUtility.LeaderRank`.
pub const LEADER_RANK: i32 = 1;

/// `ClanRole`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Role {
    pub id: i32,
    pub rank: i32,
    pub name: String,
    pub can_set_motd: bool,
    pub can_set_logo: bool,
    pub can_invite: bool,
    pub can_kick: bool,
    pub can_promote: bool,
    pub can_demote: bool,
    pub can_set_player_notes: bool,
    pub can_access_logs: bool,
    pub can_access_score_events: bool,
}

/// `ClanMember`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Member {
    pub steam_id: u64,
    pub role_id: i32,
    pub joined: i64,
    pub last_seen: i64,
    pub notes: Option<String>,
    pub notes_timestamp: i64,
}

/// `ClanInvite` (`recruiter`, `timestamp`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Invite {
    pub steam_id: u64,
    pub recruiter: u64,
    pub timestamp: i64,
}

/// A `logs` row: event key and up to four arguments.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LogEntry {
    pub timestamp: i64,
    pub event: String,
    pub args: Vec<String>,
}

/// A `score_events` row (`ClanScoreEvent`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScoreEvent {
    pub timestamp: i64,
    pub kind: i32,
    pub score: i32,
    pub multiplier: i32,
    pub steam_id: u64,
    pub other_steam_id: Option<u64>,
    pub other_clan_id: Option<i64>,
    pub arg1: Option<String>,
    pub arg2: Option<String>,
}

/// A `clans` row with its roles, members, invites, logs and score events.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Clan {
    pub id: i64,
    pub name: String,
    pub created: i64,
    pub creator: u64,
    pub motd: Option<String>,
    pub motd_timestamp: i64,
    pub motd_author: u64,
    pub logo: Option<Vec<u8>>,
    /// `Color32.ToInt32` (an unset colour reads as 0).
    pub color: i32,
    pub score: i64,
    /// By rank, then id (`ListRoles`).
    pub roles: Vec<Role>,
    pub members: Vec<Member>,
    /// By timestamp (`ListInvites`).
    pub invites: Vec<Invite>,
    pub logs: Vec<LogEntry>,
    pub score_events: Vec<ScoreEvent>,
}

impl Clan {
    pub fn role(&self, id: i32) -> Option<&Role> {
        self.roles.iter().find(|r| r.id == id)
    }

    pub fn member(&self, steam_id: u64) -> Option<&Member> {
        self.members.iter().find(|m| m.steam_id == steam_id)
    }

    /// port: LocalClan.TryGetRank
    pub fn rank_of(&self, steam_id: u64) -> Option<i32> {
        self.role(self.member(steam_id)?.role_id).map(|r| r.rank)
    }

    /// port: LocalClan.CheckRole — the leader passes every test.
    pub fn check_role(&self, steam_id: u64, test: impl Fn(&Role) -> bool) -> bool {
        let Some(r) = self.member(steam_id).and_then(|m| self.role(m.role_id)) else {
            return false;
        };
        r.rank == LEADER_RANK || test(r)
    }

    /// port: LocalClan.OtherLeaderCount
    pub fn other_leaders(&self, exclude: u64) -> usize {
        self.members.iter().filter(|m| m.steam_id != exclude && self.rank_of(m.steam_id) == Some(LEADER_RANK)).count()
    }

    /// `ListRoles` / `ListMembers` order: roles by rank then id, members by role rank then join.
    pub fn sort(&mut self) {
        self.roles.sort_by_key(|r| (r.rank, r.id));
        let rank = |m: &Member, roles: &[Role]| roles.iter().find(|r| r.id == m.role_id).map_or(i32::MAX, |r| r.rank);
        let roles = self.roles.clone();
        self.members.sort_by_key(|m| (rank(m, &roles), m.joined));
    }

    pub fn log(&mut self, now: i64, event: &str, args: &[String]) {
        self.logs.push(LogEntry { timestamp: now, event: event.to_owned(), args: args.to_vec() });
    }
}

/// The backend (`LocalClanBackend`) and its database tables, plus the change sink's queue.
#[derive(Resource, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Clans {
    /// Live clans by id (deleted ones are dropped: `deleted IS NULL` everywhere).
    pub clans: BTreeMap<i64, Clan>,
    /// `clans.clan_id` AUTOINCREMENT: the last id handed out.
    pub last_id: i64,
    /// `LocalClanBackend.MaxMemberCount` (`clan.maxmembercount`; 0 = no limit).
    #[serde(skip)]
    pub max_members: i32,
    #[serde(skip)]
    pub events: Vec<Event>,
    /// Changed since the clan file was last written.
    #[serde(skip)]
    pub dirty: bool,
    /// `ClanManager._leaderboardCache` with its age (sim seconds).
    #[serde(skip)]
    pub leaderboard: Option<(f32, Vec<(i64, String, i64)>)>,
}

impl Clans {
    /// port: LocalClanDatabase.FindClanByMember
    pub fn clan_of(&self, steam_id: u64) -> Option<i64> {
        self.clans.values().find(|c| c.member(steam_id).is_some()).map(|c| c.id)
    }

    /// port: LocalClanBackend.Get — ids ≤ 0 and unknown ones are `NotFound`.
    pub fn get(&self, id: i64) -> Result<&Clan, ClanResult> {
        self.clans.get(&id).filter(|_| id > 0).ok_or(ClanResult::NotFound)
    }

    /// The change sink's event, and the clan file due a write (`store`).
    pub(super) fn push(&mut self, e: Event) {
        self.events.push(e);
        self.dirty = true;
    }

    pub(super) fn changed(&mut self, id: i64, members: bool) {
        self.push(Event::ClanChanged { clan: id, members });
    }

    fn full(&self, c: &Clan) -> bool {
        self.max_members > 0 && c.members.len() as i32 >= self.max_members
    }

    /// port: LocalClanBackend.Create — a unique name (case-insensitive), Leader and Member roles,
    /// the founder as leader; one clan per player.
    pub fn create(&mut self, leader: u64, name: &str, now: i64) -> Result<i64, ClanResult> {
        let lower = name.to_lowercase();
        if self.clans.values().any(|c| c.name.to_lowercase() == lower) {
            return Err(ClanResult::DuplicateName);
        }
        if self.clan_of(leader).is_some() {
            return Err(ClanResult::AlreadyInAClan);
        }
        self.last_id += 1;
        let id = self.last_id;
        let all = |id, rank, name: &str, leader| Role {
            id,
            rank,
            name: name.to_owned(),
            can_set_motd: leader,
            can_set_logo: leader,
            can_invite: leader,
            can_kick: leader,
            can_promote: leader,
            can_demote: leader,
            can_set_player_notes: leader,
            can_access_logs: leader,
            can_access_score_events: true,
        };
        let mut c = Clan { id, name: name.to_owned(), created: now, creator: leader, ..Default::default() };
        c.roles = vec![all(1, 1, "Leader", true), all(2, 2, "Member", false)];
        c.members.push(Member { steam_id: leader, role_id: 1, joined: now, last_seen: now, ..Default::default() });
        c.log(now, "founded", &[leader.to_string()]);
        self.clans.insert(id, c);
        self.push(Event::MembershipChanged { steam_id: leader, clan: id });
        Ok(id)
    }

    /// port: LocalClan.Invite — room left, the inviter may invite, the player in no clan and not
    /// already invited here.
    pub fn invite(&mut self, id: i64, steam_id: u64, by: u64, now: i64) -> ClanResult {
        let member_elsewhere = self.clan_of(steam_id).is_some();
        let full = self.clans.get(&id).is_some_and(|c| self.full(c));
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if full {
            return ClanResult::ClanIsFull;
        }
        if !c.check_role(by, |r| r.can_invite) {
            return ClanResult::NoPermission;
        }
        if member_elsewhere || c.invites.iter().any(|i| i.steam_id == steam_id) {
            return ClanResult::Fail;
        }
        c.invites.push(Invite { steam_id, recruiter: by, timestamp: now });
        c.log(now, "invite", &[by.to_string(), steam_id.to_string()]);
        self.changed(id, false);
        self.push(Event::InvitationCreated { steam_id, clan: id });
        ClanResult::Success
    }

    /// port: LocalClan.CancelInvite — the invited player declining, or an inviter cancelling.
    pub fn cancel_invite(&mut self, id: i64, steam_id: u64, by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if steam_id != by && !c.check_role(by, |r| r.can_invite) {
            return ClanResult::NoPermission;
        }
        let Some(i) = c.invites.iter().position(|i| i.steam_id == steam_id) else {
            return ClanResult::Fail;
        };
        c.invites.remove(i);
        match steam_id == by {
            true => c.log(now, "decline_invite", &[by.to_string()]),
            false => c.log(now, "cancel_invite", &[by.to_string(), steam_id.to_string()]),
        }
        self.changed(id, false);
        ClanResult::Success
    }

    /// port: LocalClan.AcceptInvite — the invite turns into a member of the lowest role (one clan
    /// per player: a member elsewhere fails).
    pub fn accept_invite(&mut self, id: i64, steam_id: u64, now: i64) -> ClanResult {
        let member_elsewhere = self.clan_of(steam_id).is_some();
        let full = self.clans.get(&id).is_some_and(|c| self.full(c));
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if full {
            return ClanResult::ClanIsFull;
        }
        let Some(i) = c.invites.iter().position(|i| i.steam_id == steam_id).filter(|_| !member_elsewhere) else {
            return ClanResult::Fail;
        };
        c.invites.remove(i);
        let Some(role) = c.roles.iter().max_by_key(|r| r.rank).map(|r| r.id) else { return ClanResult::Fail };
        c.members.push(Member { steam_id, role_id: role, joined: now, last_seen: now, ..Default::default() });
        c.sort();
        c.log(now, "accept_invite", &[steam_id.to_string()]);
        self.changed(id, true);
        self.push(Event::MembershipChanged { steam_id, clan: id });
        ClanResult::Success
    }

    /// port: LocalClan.Kick — leaving (the last member disbands; the only leader cannot leave),
    /// or kicking someone of a lower rank (any rank for a leader).
    pub fn kick(&mut self, id: i64, steam_id: u64, by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        let Some(rank) = c.rank_of(steam_id) else { return ClanResult::NotFound };
        let leaving = steam_id == by;
        if !leaving {
            if !c.check_role(by, |r| r.can_kick) {
                return ClanResult::NoPermission;
            }
            let Some(by_rank) = c.rank_of(by) else { return ClanResult::NotFound };
            if rank <= by_rank && by_rank != LEADER_RANK {
                return ClanResult::NoPermission;
            }
        } else if c.members.len() == 1 {
            return self.disband(id, by);
        } else if rank == LEADER_RANK && c.other_leaders(steam_id) == 0 {
            return ClanResult::CannotKickLeader;
        }
        c.members.retain(|m| m.steam_id != steam_id);
        match leaving {
            true => c.log(now, "leave", &[steam_id.to_string()]),
            false => c.log(now, "kick", &[by.to_string(), steam_id.to_string()]),
        }
        self.changed(id, true);
        self.push(Event::MembershipChanged { steam_id, clan: 0 });
        ClanResult::Success
    }

    /// port: LocalClan.Disband — leaders only; every member leaves.
    pub fn disband(&mut self, id: i64, by: u64) -> ClanResult {
        let Some(c) = self.clans.get(&id) else { return ClanResult::NotFound };
        if c.rank_of(by) != Some(LEADER_RANK) {
            return ClanResult::NoPermission;
        }
        let members: Vec<u64> = c.members.iter().map(|m| m.steam_id).collect();
        self.clans.remove(&id);
        for steam_id in members {
            self.push(Event::MembershipChanged { steam_id, clan: 0 });
        }
        ClanResult::Success
    }
}
