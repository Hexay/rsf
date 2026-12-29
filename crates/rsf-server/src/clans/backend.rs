//! port: LocalClanBackend (Rust.Clans.Local) — the clan cache over the database: get by id or
//! member, create, invitations, leaderboard. A database error is an exception in vanilla: the
//! async handler logs it and answers nothing, so it travels as `Err` to the RPC.

use std::collections::HashMap;

use super::clan::Clan;
use super::db::{CONSTRAINT_UNIQUE, Db, DbResult, constraint};
use super::model::{ClanResult, Invitation, LeaderboardEntry, Role, source};
use super::tracker::Events;

/// The clock of one call: `ClanUtility.Timestamp()` (Unix ms) and realtime (`RealTimeSince`).
#[derive(Debug, Clone, Copy)]
pub struct Now {
    pub ms: i64,
    pub real: f32,
}

pub type Found = Result<i64, ClanResult>;

#[derive(Debug)]
pub struct Backend {
    pub db: Db,
    /// `MaxMemberCount` (`clan.maxmembercount`, at least 0).
    pub max_member_count: i32,
    /// `_clans`: a looked-up id that was not found stays cached as `None`.
    clans: HashMap<i64, Option<Clan>>,
    pub events: Events,
}

impl Backend {
    pub fn new(db: Db, max_member_count: i32) -> Self {
        Self { db, max_member_count: max_member_count.max(0), clans: HashMap::new(), events: Events::default() }
    }

    pub fn clan(&self, id: i64) -> Option<&Clan> {
        self.clans.get(&id)?.as_ref()
    }

    pub fn clan_mut(&mut self, id: i64) -> Option<&mut Clan> {
        self.clans.get_mut(&id)?.as_mut()
    }

    /// port: LocalClanBackend.TryGet — the cache only.
    #[crate::probe::hit]
    pub fn try_get(&self, id: i64) -> Option<&Clan> {
        self.clan(id)
    }

    /// port: LocalClanBackend.TryGetClan — load and cache on first use.
    #[crate::probe::hit]
    fn try_get_clan(&mut self, id: i64, now: Now) -> DbResult<bool> {
        if let Some(c) = self.clans.get(&id) {
            return Ok(c.is_some());
        }
        let mut clan = Clan { clan_id: id, refreshed: now.real, ..Default::default() };
        let found = clan.refresh(&self.db, source::ALL)?;
        self.clans.insert(id, found.then_some(clan));
        Ok(found)
    }

    /// A replay's start: the clan is in vanilla's memory already, its members' `lastSeen` as of its last refresh,
    /// so never later than the database's.
    pub fn restore_last_seen(&mut self, id: i64, seen: &HashMap<u64, i64>, now: Now) -> DbResult<()> {
        if !self.try_get_clan(id, now)? {
            // Gotcha: the miss is cached too, and a clan founded in the window may get this id
            self.clans.remove(&id);
        }
        for m in self.clan_mut(id).into_iter().flat_map(|c| &mut c.members) {
            m.last_seen = seen.get(&m.steam_id).map_or(m.last_seen, |&t| t.min(m.last_seen));
        }
        Ok(())
    }

    /// port: LocalClanBackend.Get
    #[crate::probe::hit]
    pub fn get(&mut self, id: i64, now: Now) -> DbResult<Found> {
        if id <= 0 {
            return Ok(Err(ClanResult::NotFound));
        }
        Ok(if self.try_get_clan(id, now)? { Ok(id) } else { Err(ClanResult::NotFound) })
    }

    /// port: LocalClanBackend.GetByMember
    #[crate::probe::hit]
    pub fn get_by_member(&mut self, steam_id: u64, now: Now) -> DbResult<Found> {
        let Some(id) = self.db.find_clan_by_member(steam_id)? else {
            return Ok(Err(ClanResult::NoClan));
        };
        Ok(if self.try_get_clan(id, now)? { Ok(id) } else { Err(ClanResult::NotFound) })
    }

    /// port: LocalClanBackend.Create — the clan, its Leader (rank 1) and Member roles, the leader
    /// as its first member, a "founded" log.
    #[crate::probe::hit]
    pub fn create(&mut self, leader: u64, name: &str, now: Now) -> DbResult<Found> {
        self.db.begin()?;
        let id = match self.create_rows(leader, name, now) {
            Ok(Ok(id)) => {
                self.db.commit()?;
                id
            }
            Ok(Err(r)) => {
                self.db.rollback();
                return Ok(Err(r));
            }
            Err(e) => {
                self.db.rollback();
                return Err(e);
            }
        };
        // Vanilla throws "Couldn't find the clan we just created?".
        if !self.try_get_clan(id, now)? {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        self.events.membership_changed(leader, id);
        Ok(Ok(id))
    }

    fn create_rows(&self, leader: u64, name: &str, now: Now) -> DbResult<Found> {
        let unique = |e: &rusqlite::Error| constraint(e) == Some(CONSTRAINT_UNIQUE);
        let id = match self.db.create_clan(name, leader, now.ms) {
            Ok(Some(id)) => id,
            Ok(None) => return Err(rusqlite::Error::QueryReturnedNoRows),
            Err(e) if unique(&e) => return Ok(Err(ClanResult::DuplicateName)),
            Err(e) => return Err(e),
        };
        let all = Role {
            name: "Leader".into(),
            can_set_motd: true,
            can_set_logo: true,
            can_invite: true,
            can_kick: true,
            can_promote: true,
            can_demote: true,
            can_set_player_notes: true,
            can_access_logs: true,
            can_access_score_events: true,
            ..Default::default()
        };
        let leader_role = self.db.create_role(id, &all)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        let member = Role { name: "Member".into(), can_access_score_events: true, ..Default::default() };
        self.db.create_role(id, &member)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        match self.db.create_member(id, leader, leader_role, now.ms) {
            Ok(true) => {}
            Ok(false) => return Err(rusqlite::Error::QueryReturnedNoRows),
            Err(e) if unique(&e) => return Ok(Err(ClanResult::AlreadyInAClan)),
            Err(e) => return Err(e),
        }
        self.db.append_log(id, "founded", &[leader.to_string()], now.ms)?;
        Ok(Ok(id))
    }

    /// port: LocalClanBackend.ListInvitations
    #[crate::probe::hit]
    pub fn list_invitations(&self, steam_id: u64) -> DbResult<Vec<Invitation>> {
        self.db.list_invitations(steam_id)
    }

    /// port: LocalClanBackend.GetLeaderboard (limit 100)
    #[crate::probe::hit]
    pub fn leaderboard(&self) -> DbResult<Vec<LeaderboardEntry>> {
        self.db.list_top_clans(100)
    }

    /// port: LocalClan.Changed — queue the change for the tracker, then re-read those sources.
    #[crate::probe::hit]
    pub fn changed(&mut self, id: i64, sources: u32) -> DbResult<()> {
        self.events.clan_changed(id, sources);
        if let Some(Some(c)) = self.clans.get_mut(&id) {
            c.refresh(&self.db, sources)?;
        }
        Ok(())
    }

    /// port: LocalClan.RefreshIfStale
    #[crate::probe::hit]
    pub fn refresh_if_stale(&mut self, id: i64, now: Now) -> DbResult<()> {
        match self.clans.get_mut(&id) {
            Some(Some(c)) => c.refresh_if_stale(&self.db, now.real),
            _ => Ok(()),
        }
    }

    /// port: LocalClanBackend.ClanDisbanded — dropped from the cache.
    #[crate::probe::hit]
    pub fn disbanded(&mut self, id: i64) {
        self.clans.remove(&id);
        self.events.disbanded.push(id);
    }
}
