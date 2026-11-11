//! port: LocalClan's clan-level changes — MOTD, logo, color, invites, joining, leaving and kicks,
//! disbanding, logs. Each checks the actor's role, writes, logs, then `Changed`. Role and member
//! edits: `ops_roles`.

use super::backend::{Backend, Now};
use super::db::{CONSTRAINT_UNIQUE, DbResult, constraint};
use super::model::{ClanResult, LEADER_RANK, LogEntry, ScoreEvent, source};

use ClanResult::*;

/// The clan an op runs on was looked up by the caller (`Backend.Get`); gone since is a failure.
macro_rules! clan {
    ($b:expr, $id:expr) => {
        match $b.clan($id) {
            Some(c) => c,
            None => return Ok(Fail),
        }
    };
}
pub(super) use clan;

impl Backend {
    fn log(&self, id: i64, event: &str, args: &[String], now: Now) -> DbResult<()> {
        self.db.append_log(id, event, args, now.ms)
    }

    /// port: LocalClan.SetMotd
    #[crate::probe::hit]
    pub fn set_motd(&mut self, id: i64, motd: &str, by: u64, now: Now) -> DbResult<ClanResult> {
        let c = clan!(self, id);
        if !c.check_role(by, |r| r.can_set_motd) {
            return Ok(NoPermission);
        }
        if c.data.motd.as_deref() == Some(motd) {
            return Ok(Success);
        }
        if !self.db.update_motd(id, motd, by, now.ms)? {
            return Ok(Fail);
        }
        self.log(id, "set_motd", &[by.to_string(), motd.to_owned()], now)?;
        self.changed(id, source::MOTD)?;
        Ok(Success)
    }

    /// port: LocalClan.SetLogo
    #[crate::probe::hit]
    pub fn set_logo(&mut self, id: i64, logo: &[u8], by: u64, now: Now) -> DbResult<ClanResult> {
        let c = clan!(self, id);
        if !c.check_role(by, |r| r.can_set_logo) {
            return Ok(NoPermission);
        }
        if c.data.logo.as_deref() == Some(logo) {
            return Ok(Success);
        }
        if !self.db.update_logo(id, logo, now.ms)? {
            return Ok(Fail);
        }
        self.log(id, "set_logo", &[by.to_string()], now)?;
        self.changed(id, source::LOGO)?;
        Ok(Success)
    }

    /// port: LocalClan.SetColor — `color` is `Color32.ToInt32`; the log has `ToHex` (RGB).
    #[crate::probe::hit]
    pub fn set_color(&mut self, id: i64, color: i32, by: u64, now: Now) -> DbResult<ClanResult> {
        let c = clan!(self, id);
        if !c.check_role(by, |r| r.can_set_logo) {
            return Ok(NoPermission);
        }
        if c.data.color == color {
            return Ok(Success);
        }
        if !self.db.update_color(id, color)? {
            return Ok(Fail);
        }
        let hex = format!("{:06X}", (color as u32) >> 8);
        self.log(id, "set_color", &[by.to_string(), hex], now)?;
        self.changed(id, source::BASIC)?;
        Ok(Success)
    }

    fn is_full(&self, id: i64) -> bool {
        let max = self.max_member_count;
        max > 0 && self.clan(id).is_some_and(|c| c.members.len() >= max as usize)
    }

    /// port: LocalClan.Invite
    #[crate::probe::hit]
    pub fn invite(&mut self, id: i64, steam_id: u64, by: u64, now: Now) -> DbResult<ClanResult> {
        if self.is_full(id) {
            return Ok(ClanIsFull);
        }
        if !clan!(self, id).check_role(by, |r| r.can_invite) {
            return Ok(NoPermission);
        }
        if !self.db.create_invite(id, steam_id, by, now.ms)? {
            return Ok(Fail);
        }
        self.log(id, "invite", &[by.to_string(), steam_id.to_string()], now)?;
        self.changed(id, source::INVITES)?;
        self.events.invitations.push((steam_id, id));
        Ok(Success)
    }

    /// port: LocalClan.CancelInvite — by the clan, or the invitee declining.
    #[crate::probe::hit]
    pub fn cancel_invite(&mut self, id: i64, steam_id: u64, by: u64, now: Now) -> DbResult<ClanResult> {
        if steam_id != by && !clan!(self, id).check_role(by, |r| r.can_invite) {
            return Ok(NoPermission);
        }
        if !self.db.delete_invite(id, steam_id)? {
            return Ok(Fail);
        }
        if steam_id == by {
            self.log(id, "decline_invite", &[by.to_string()], now)?;
        } else {
            self.log(id, "cancel_invite", &[by.to_string(), steam_id.to_string()], now)?;
        }
        self.changed(id, source::INVITES)?;
        Ok(Success)
    }

    /// port: LocalClan.AcceptInvite
    #[crate::probe::hit]
    pub fn accept_invite(&mut self, id: i64, steam_id: u64, now: Now) -> DbResult<ClanResult> {
        if self.is_full(id) {
            return Ok(ClanIsFull);
        }
        match self.db.accept_invite(id, steam_id, now.ms) {
            Ok(true) => {}
            Ok(false) => return Ok(Fail),
            Err(e) if constraint(&e) == Some(CONSTRAINT_UNIQUE) => return Ok(AlreadyInAClan),
            Err(e) => return Err(e),
        }
        self.log(id, "accept_invite", &[steam_id.to_string()], now)?;
        self.changed(id, source::MEMBERS | source::INVITES)?;
        self.events.membership_changed(steam_id, id);
        Ok(Success)
    }

    /// port: LocalClan.Kick — kicking oneself is leaving; the last member disbands.
    #[crate::probe::hit]
    pub fn kick(&mut self, id: i64, steam_id: u64, by: u64, now: Now) -> DbResult<ClanResult> {
        let c = clan!(self, id);
        let Some(rank) = c.rank(steam_id) else {
            return Ok(NotFound);
        };
        let leaving = steam_id == by;
        if !leaving {
            if !c.check_role(by, |r| r.can_kick) {
                return Ok(NoPermission);
            }
            let Some(by_rank) = c.rank(by) else {
                return Ok(NotFound);
            };
            if rank <= by_rank && by_rank != LEADER_RANK {
                return Ok(NoPermission);
            }
        } else {
            if c.members.len() == 1 {
                return self.disband(id, by, now);
            }
            if rank == LEADER_RANK && c.other_leader_count(steam_id) == 0 {
                return Ok(CannotKickLeader);
            }
        }
        if !self.db.delete_member(id, steam_id)? {
            return Ok(Fail);
        }
        if leaving {
            self.log(id, "leave", &[steam_id.to_string()], now)?;
        } else {
            self.log(id, "kick", &[by.to_string(), steam_id.to_string()], now)?;
        }
        self.changed(id, source::MEMBERS)?;
        self.events.membership_changed(steam_id, 0);
        Ok(Success)
    }

    /// port: LocalClan.Disband
    #[crate::probe::hit]
    pub fn disband(&mut self, id: i64, by: u64, now: Now) -> DbResult<ClanResult> {
        let c = clan!(self, id);
        if !c.is_leader(by) {
            return Ok(NoPermission);
        }
        let members: Vec<u64> = c.members.iter().map(|m| m.steam_id).collect();
        if !self.db.delete_clan(id, now.ms)? {
            return Ok(Fail);
        }
        self.disbanded(id);
        for m in members {
            self.events.membership_changed(m, 0);
        }
        Ok(Success)
    }

    /// port: LocalClan.UpdateLastSeen — written, not re-read.
    #[crate::probe::hit]
    pub fn update_last_seen(&mut self, id: i64, steam_id: u64, now: Now) -> DbResult<ClanResult> {
        Ok(if self.db.update_member_seen(id, steam_id, now.ms)? { Success } else { NotFound })
    }

    /// port: LocalClan.GetLogs
    #[crate::probe::hit]
    pub fn logs(&self, id: i64, limit: i64, by: u64) -> DbResult<Result<Vec<LogEntry>, ClanResult>> {
        let Some(c) = self.clan(id) else { return Ok(Err(Fail)) };
        if !c.check_role(by, |r| r.can_access_logs) {
            return Ok(Err(NoPermission));
        }
        self.db.read_logs(id, limit).map(Ok)
    }

    /// port: LocalClan.GetScoreEvents
    #[crate::probe::hit]
    pub fn score_events(&self, id: i64, limit: i64, by: u64) -> DbResult<Result<Vec<ScoreEvent>, ClanResult>> {
        let Some(c) = self.clan(id) else { return Ok(Err(Fail)) };
        if !c.check_role(by, |r| r.can_access_score_events) {
            return Ok(Err(NoPermission));
        }
        self.db.read_score_events(id, limit).map(Ok)
    }
}
