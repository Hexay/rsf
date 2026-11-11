//! port: LocalClan's role and member edits — a member's role and notes, creating, updating,
//! reordering and deleting roles (the leader rank only).

use super::backend::{Backend, Now};
use super::db::{CONSTRAINT_FOREIGNKEY, CONSTRAINT_TRIGGER, CONSTRAINT_UNIQUE, DbResult, constraint};
use super::model::{ClanResult, LEADER_RANK, Role, source};
use super::ops::clan;
use super::validator::is_null_or_white_space;

use ClanResult::*;

impl Backend {
    /// port: LocalClan.SetPlayerRole — promote or demote below one's own rank (a leader: any).
    #[crate::probe::hit]
    pub fn set_player_role(&mut self, id: i64, steam_id: u64, role_id: i32, by: u64, now: Now) -> DbResult<ClanResult> {
        let c = clan!(self, id);
        let Some(member) = c.member(steam_id) else {
            return Ok(NotFound);
        };
        let member_role = member.role_id;
        let Some(old) = c.role(member_role) else {
            return Ok(Fail);
        };
        let Some(new) = c.role(role_id) else {
            return Ok(NotFound);
        };
        let Some(rank) = c.rank(by) else {
            return Ok(NotFound);
        };
        if (old.rank <= rank || new.rank <= rank) && rank != LEADER_RANK {
            return Ok(NoPermission);
        }
        let allowed = if new.rank < old.rank {
            c.check_role(by, |r| r.can_promote)
        } else {
            c.check_role(by, |r| r.can_demote)
        };
        if !allowed {
            return Ok(NoPermission);
        }
        if member_role == role_id {
            return Ok(Success);
        }
        if rank == LEADER_RANK && steam_id == by && c.other_leader_count(steam_id) == 0 {
            return Ok(CannotDemoteLeader);
        }
        let names = [old.name.clone(), new.name.clone()];
        if !self.db.update_member_role(id, steam_id, role_id)? {
            return Ok(Fail);
        }
        let [a, b] = names;
        self.db.append_log(id, "change_role", &[by.to_string(), steam_id.to_string(), a, b], now.ms)?;
        self.changed(id, source::MEMBERS)?;
        Ok(Success)
    }

    /// port: LocalClan.SetPlayerNotes
    #[crate::probe::hit]
    pub fn set_player_notes(&mut self, id: i64, steam_id: u64, notes: &str, by: u64, now: Now) -> DbResult<ClanResult> {
        let c = clan!(self, id);
        if !c.check_role(by, |r| r.can_set_player_notes) {
            return Ok(NoPermission);
        }
        let Some(m) = c.member(steam_id) else {
            return Ok(NotFound);
        };
        if m.notes.as_deref() == Some(notes) {
            return Ok(Success);
        }
        if !self.db.update_member_notes(id, steam_id, notes, now.ms)? {
            return Ok(Fail);
        }
        self.db.append_log(id, "set_notes", &[by.to_string(), steam_id.to_string(), notes.to_owned()], now.ms)?;
        self.changed(id, source::MEMBERS)?;
        Ok(Success)
    }

    fn leader_only(&self, id: i64, by: u64) -> bool {
        self.clan(id).is_some_and(|c| c.is_leader(by))
    }

    /// A unique-constraint failure is `DuplicateName`.
    fn named<T>(r: DbResult<T>) -> DbResult<Result<T, ClanResult>> {
        match r {
            Ok(v) => Ok(Ok(v)),
            Err(e) if constraint(&e) == Some(CONSTRAINT_UNIQUE) => Ok(Err(DuplicateName)),
            Err(e) => Err(e),
        }
    }

    /// port: LocalClan.CreateRole
    #[crate::probe::hit]
    pub fn create_role(&mut self, id: i64, role: &Role, by: u64, now: Now) -> DbResult<ClanResult> {
        if is_null_or_white_space(&role.name) {
            return Ok(InvalidTextEmpty);
        }
        if !self.leader_only(id, by) {
            return Ok(NoPermission);
        }
        match Self::named(self.db.create_role(id, role))? {
            Ok(Some(_)) => {}
            Ok(None) => return Ok(Fail),
            Err(r) => return Ok(r),
        }
        self.db.append_log(id, "create_role", &[by.to_string(), role.name.clone()], now.ms)?;
        self.changed(id, source::ROLES)?;
        Ok(Success)
    }

    /// port: LocalClan.UpdateRole — the leader role only takes a new name.
    #[crate::probe::hit]
    pub fn update_role(&mut self, id: i64, role: &Role, by: u64, now: Now) -> DbResult<ClanResult> {
        if is_null_or_white_space(&role.name) {
            return Ok(InvalidTextEmpty);
        }
        if !self.leader_only(id, by) {
            return Ok(NoPermission);
        }
        let Some(old) = clan!(self, id).role(role.role_id).cloned() else {
            return Ok(NotFound);
        };
        let written = if old.rank == LEADER_RANK {
            self.db.update_role_name(id, role.role_id, &role.name)
        } else {
            self.db.update_role(id, role)
        };
        match Self::named(written)? {
            Ok(true) => {}
            Ok(false) => return Ok(Fail),
            Err(r) => return Ok(r),
        }
        if role.name != old.name {
            self.db.append_log(id, "update_role_renamed", &[by.to_string(), old.name, role.name.clone()], now.ms)?;
        } else {
            self.db.append_log(id, "update_role", &[by.to_string(), role.name.clone()], now.ms)?;
        }
        self.changed(id, source::ROLES)?;
        Ok(Success)
    }

    /// port: LocalClan.SwapRoleRanks — never the leader role.
    #[crate::probe::hit]
    pub fn swap_role_ranks(&mut self, id: i64, a: i32, b: i32, by: u64, now: Now) -> DbResult<ClanResult> {
        if !self.leader_only(id, by) {
            return Ok(NoPermission);
        }
        let c = clan!(self, id);
        let (Some(ra), Some(rb)) = (c.role(a).cloned(), c.role(b).cloned()) else {
            return Ok(NotFound);
        };
        if ra.rank == LEADER_RANK || rb.rank == LEADER_RANK {
            return Ok(CannotSwapLeader);
        }
        if !self.db.swap_role_ranks(id, a, b)? {
            return Ok(Fail);
        }
        self.db.append_log(id, "swap_roles", &[by.to_string(), ra.name, rb.name], now.ms)?;
        self.changed(id, source::ROLES)?;
        Ok(Success)
    }

    /// port: LocalClan.DeleteRole — a role still held fails the members' foreign key.
    #[crate::probe::hit]
    pub fn delete_role(&mut self, id: i64, role_id: i32, by: u64, now: Now) -> DbResult<ClanResult> {
        if !self.leader_only(id, by) {
            return Ok(NoPermission);
        }
        let Some(role) = clan!(self, id).role(role_id).cloned() else {
            return Ok(NotFound);
        };
        if role.rank == LEADER_RANK {
            return Ok(CannotDeleteLeader);
        }
        let deleted = match self.db.delete_role(id, role_id) {
            Ok(d) => d,
            Err(e) if matches!(constraint(&e), Some(CONSTRAINT_FOREIGNKEY | CONSTRAINT_TRIGGER)) => return Ok(RoleNotEmpty),
            Err(e) => return Err(e),
        };
        if !deleted {
            return Ok(Fail);
        }
        self.db.append_log(id, "delete_role", &[by.to_string(), role.name], now.ms)?;
        self.changed(id, source::ROLES)?;
        Ok(Success)
    }
}
