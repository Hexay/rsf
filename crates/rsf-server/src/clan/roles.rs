//! `LocalClan`'s role, profile and score operations: player roles and notes, role create /
//! update / swap / delete (leaders only), MOTD, logo and colour, score events.

use super::ClanResult;
use super::backend::{Clans, LEADER_RANK, Role, ScoreEvent};

impl Clans {
    /// port: LocalClan.SetPlayerRole — both roles below the setter's rank (a leader may set any),
    /// promote/demote permission by direction; the last leader cannot demote themself.
    pub fn set_player_role(&mut self, id: i64, steam_id: u64, role_id: i32, by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        let Some(m) = c.member(steam_id).cloned() else { return ClanResult::NotFound };
        let Some(old) = c.role(m.role_id).cloned() else { return ClanResult::Fail };
        let Some(new) = c.role(role_id).cloned() else { return ClanResult::NotFound };
        let Some(rank) = c.rank_of(by) else { return ClanResult::NotFound };
        if (old.rank <= rank || new.rank <= rank) && rank != LEADER_RANK {
            return ClanResult::NoPermission;
        }
        let allowed = match new.rank < old.rank {
            true => c.check_role(by, |r| r.can_promote),
            false => c.check_role(by, |r| r.can_demote),
        };
        if !allowed {
            return ClanResult::NoPermission;
        }
        if m.role_id == role_id {
            return ClanResult::Success;
        }
        if rank == LEADER_RANK && steam_id == by && c.other_leaders(steam_id) == 0 {
            return ClanResult::CannotDemoteLeader;
        }
        if let Some(m) = c.members.iter_mut().find(|m| m.steam_id == steam_id) {
            m.role_id = role_id;
        }
        c.sort();
        c.log(now, "change_role", &[by.to_string(), steam_id.to_string(), old.name, new.name]);
        self.changed(id, true);
        ClanResult::Success
    }

    /// port: LocalClan.SetPlayerNotes
    pub fn set_player_notes(&mut self, id: i64, steam_id: u64, notes: &str, by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if !c.check_role(by, |r| r.can_set_player_notes) {
            return ClanResult::NoPermission;
        }
        let Some(m) = c.members.iter_mut().find(|m| m.steam_id == steam_id) else { return ClanResult::NotFound };
        if m.notes.as_deref() == Some(notes) {
            return ClanResult::Success;
        }
        m.notes = Some(notes.to_owned());
        m.notes_timestamp = now;
        c.log(now, "set_notes", &[by.to_string(), steam_id.to_string(), notes.to_owned()]);
        self.changed(id, true);
        ClanResult::Success
    }

    /// port: LocalClan.CreateRole — the next id and the lowest rank; names unique per clan.
    pub fn create_role(&mut self, id: i64, name: &str, by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if name.trim().is_empty() {
            return ClanResult::InvalidTextEmpty;
        }
        if c.rank_of(by) != Some(LEADER_RANK) {
            return ClanResult::NoPermission;
        }
        if c.roles.iter().any(|r| r.name == name) {
            return ClanResult::DuplicateName;
        }
        let next_id = c.roles.iter().map(|r| r.id).max().unwrap_or(0) + 1;
        let rank = c.roles.iter().map(|r| r.rank).max().unwrap_or(0) + 1;
        c.roles.push(Role { id: next_id, rank, name: name.to_owned(), ..Default::default() });
        c.log(now, "create_role", &[by.to_string(), name.to_owned()]);
        self.changed(id, false);
        ClanResult::Success
    }

    /// port: LocalClan.UpdateRole — the leader role only renames; a taken name is
    /// `DuplicateName` (ignored for the leader role: `Fail`).
    pub fn update_role(&mut self, id: i64, role: &Role, by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if role.name.trim().is_empty() {
            return ClanResult::InvalidTextEmpty;
        }
        if c.rank_of(by) != Some(LEADER_RANK) {
            return ClanResult::NoPermission;
        }
        let Some(old) = c.role(role.id).cloned() else { return ClanResult::NotFound };
        let taken = c.roles.iter().any(|r| r.id != role.id && r.name == role.name);
        if taken {
            return if old.rank == LEADER_RANK { ClanResult::Fail } else { ClanResult::DuplicateName };
        }
        if let Some(r) = c.roles.iter_mut().find(|r| r.id == role.id) {
            *r = if old.rank == LEADER_RANK {
                Role { name: role.name.clone(), ..old.clone() }
            } else {
                Role { id: old.id, rank: old.rank, ..role.clone() }
            };
        }
        match role.name != old.name {
            true => c.log(now, "update_role_renamed", &[by.to_string(), old.name, role.name.clone()]),
            false => c.log(now, "update_role", &[by.to_string(), role.name.clone()]),
        }
        self.changed(id, false);
        ClanResult::Success
    }

    /// port: LocalClan.SwapRoleRanks — never the leader role.
    pub fn swap_role_ranks(&mut self, id: i64, a: i32, b: i32, by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if c.rank_of(by) != Some(LEADER_RANK) {
            return ClanResult::NoPermission;
        }
        let (Some(ra), Some(rb)) = (c.role(a).cloned(), c.role(b).cloned()) else { return ClanResult::NotFound };
        if ra.rank == LEADER_RANK || rb.rank == LEADER_RANK {
            return ClanResult::CannotSwapLeader;
        }
        for r in c.roles.iter_mut() {
            if r.id == a {
                r.rank = rb.rank;
            } else if r.id == b {
                r.rank = ra.rank;
            }
        }
        c.sort();
        c.log(now, "swap_roles", &[by.to_string(), ra.name, rb.name]);
        self.changed(id, false);
        ClanResult::Success
    }

    /// port: LocalClan.DeleteRole — never the leader role, nor one a member holds.
    pub fn delete_role(&mut self, id: i64, role_id: i32, by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if c.rank_of(by) != Some(LEADER_RANK) {
            return ClanResult::NoPermission;
        }
        let Some(role) = c.role(role_id).cloned() else { return ClanResult::NotFound };
        if role.rank == LEADER_RANK {
            return ClanResult::CannotDeleteLeader;
        }
        if c.members.iter().any(|m| m.role_id == role_id) {
            return ClanResult::RoleNotEmpty;
        }
        c.roles.retain(|r| r.id != role_id);
        c.log(now, "delete_role", &[by.to_string(), role.name]);
        self.changed(id, false);
        ClanResult::Success
    }

    /// port: LocalClan.SetMotd
    pub fn set_motd(&mut self, id: i64, motd: &str, by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if !c.check_role(by, |r| r.can_set_motd) {
            return ClanResult::NoPermission;
        }
        if c.motd.as_deref() == Some(motd) {
            return ClanResult::Success;
        }
        (c.motd, c.motd_timestamp, c.motd_author) = (Some(motd.to_owned()), now, by);
        c.log(now, "set_motd", &[by.to_string(), motd.to_owned()]);
        self.changed(id, false);
        ClanResult::Success
    }

    /// port: LocalClan.SetLogo
    pub fn set_logo(&mut self, id: i64, logo: &[u8], by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if !c.check_role(by, |r| r.can_set_logo) {
            return ClanResult::NoPermission;
        }
        if c.logo.as_deref() == Some(logo) {
            return ClanResult::Success;
        }
        c.logo = Some(logo.to_vec());
        c.log(now, "set_logo", &[by.to_string()]);
        self.changed(id, false);
        ClanResult::Success
    }

    /// port: LocalClan.SetColor — the log names it `RRGGBB` (`Color32.ToHex`).
    pub fn set_color(&mut self, id: i64, color: [u8; 4], by: u64, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if !c.check_role(by, |r| r.can_set_logo) {
            return ClanResult::NoPermission;
        }
        let packed = i32::from_be_bytes(color);
        if c.color == packed {
            return ClanResult::Success;
        }
        c.color = packed;
        let hex = format!("{:02X}{:02X}{:02X}", color[0], color[1], color[2]);
        c.log(now, "set_color", &[by.to_string(), hex]);
        self.changed(id, false);
        ClanResult::Success
    }

    /// port: LocalClan.AddScoreEvent (+ LocalClanDatabase.AppendScoreEvent): the event logged and
    /// `score × multiplier` added.
    pub fn add_score_event(&mut self, id: i64, mut e: ScoreEvent, now: i64) -> ClanResult {
        let Some(c) = self.clans.get_mut(&id) else { return ClanResult::NotFound };
        if e.timestamp <= 0 {
            e.timestamp = now;
        }
        c.score += i64::from(e.score) * i64::from(e.multiplier);
        c.score_events.push(e);
        self.changed(id, false);
        ClanResult::Success
    }
}
