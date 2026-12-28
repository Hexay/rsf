//! port: LocalClanDatabase (Rust.Clans.Local) — the members and logs tables. See `db`.

use rusqlite::params;

use super::db::{Db, DbResult, get_i64, get_u64, sid};
use super::model::{LogEntry, Member};

impl Db {
    /// port: LocalClanDatabase.AppendLog(long,string) — up to four arguments, stored as text.
    /// port: LocalClanDatabase.AppendLog(long,string,T1)
    /// port: LocalClanDatabase.AppendLog(long,string,T1,T2)
    /// port: LocalClanDatabase.AppendLog(long,string,T1,T2,T3)
    /// port: LocalClanDatabase.AppendLog(long,string,T1,T2,T3,T4)
    #[crate::probe::hit]
    pub fn append_log(&self, clan_id: i64, event: &str, args: &[String], now: i64) -> DbResult<()> {
        let a = |i: usize| args.get(i).map(String::as_str);
        self.c().execute(
            "INSERT INTO logs (clan_id, timestamp, event, arg1, arg2, arg3, arg4) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![clan_id, self.stamp(now), event, a(0), a(1), a(2), a(3)],
        )?;
        Ok(())
    }

    /// port: LocalClanDatabase.ReadLogs — newest first.
    #[crate::probe::hit]
    pub fn read_logs(&self, clan_id: i64, limit: i64) -> DbResult<Vec<LogEntry>> {
        let c = self.c();
        let mut s = c.prepare(
            "SELECT timestamp, event, arg1, arg2, arg3, arg4 FROM logs WHERE clan_id = ?1 ORDER BY timestamp DESC LIMIT ?2",
        )?;
        let rows = s.query_map(params![clan_id, limit.clamp(10, 1000)], |r| {
            Ok(LogEntry {
                timestamp: get_i64(r, 0)?,
                event: r.get(1)?,
                args: [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?],
            })
        })?;
        rows.collect()
    }

    /// port: LocalClanDatabase.CreateMember(long clanId, ulong steamId) — in the lowest-ranked role.
    #[crate::probe::hit]
    pub fn create_member_lowest(&self, clan_id: i64, steam_id: u64, now: i64) -> DbResult<bool> {
        let n = self.c().execute(
            "INSERT OR IGNORE INTO members (clan_id, user_id, role_id, joined, seen)
             SELECT ?1, ?2, MAX(r.role_id), ?3, ?3
             FROM (SELECT role_id FROM roles WHERE clan_id = ?1 ORDER BY rank DESC LIMIT 1) r",
            params![clan_id, sid(steam_id), self.stamp(now)],
        )?;
        Ok(n > 0)
    }

    /// port: LocalClanDatabase.CreateMember(long clanId, ulong steamId, int roleId)
    #[crate::probe::hit]
    pub fn create_member(&self, clan_id: i64, steam_id: u64, role_id: i32, now: i64) -> DbResult<bool> {
        let n = self.c().execute(
            "INSERT INTO members (clan_id, user_id, role_id, joined, seen) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![clan_id, sid(steam_id), role_id, self.stamp(now)],
        )?;
        Ok(n > 0)
    }

    /// port: LocalClanDatabase.ListMembers — by role rank, then join time.
    #[crate::probe::hit]
    pub fn list_members(&self, clan_id: i64) -> DbResult<Vec<Member>> {
        let c = self.c();
        let mut s = c.prepare(
            "SELECT m.user_id, m.role_id, m.joined, m.seen, m.notes, m.notes_timestamp
             FROM members m LEFT JOIN roles r ON r.clan_id = ?1 AND r.role_id = m.role_id
             WHERE m.clan_id = ?1 ORDER BY r.rank ASC, joined ASC",
        )?;
        let rows = s.query_map([clan_id], |r| {
            Ok(Member {
                steam_id: get_u64(r, 0)?,
                role_id: get_i64(r, 1)? as i32,
                joined: get_i64(r, 2)?,
                last_seen: get_i64(r, 3)?,
                notes: r.get(4)?,
            })
        })?;
        rows.collect()
    }

    /// `UPDATE members … WHERE clan_id AND user_id`; whether a row changed.
    fn update_member(&self, set: &str, values: &[&dyn rusqlite::ToSql], clan_id: i64, steam_id: u64) -> DbResult<bool> {
        let n = values.len();
        let sql = format!("UPDATE members SET {set} WHERE clan_id = ?{} AND user_id = ?{}", n + 1, n + 2);
        let user = sid(steam_id);
        let mut all: Vec<&dyn rusqlite::ToSql> = values.to_vec();
        all.push(&clan_id);
        all.push(&user);
        Ok(self.c().execute(&sql, all.as_slice())? > 0)
    }

    /// port: LocalClanDatabase.UpdateMemberLastSeen
    #[crate::probe::hit]
    pub fn update_member_seen(&self, clan_id: i64, steam_id: u64, now: i64) -> DbResult<bool> {
        self.update_member("seen = ?1", &[&self.stamp(now)], clan_id, steam_id)
    }

    /// port: LocalClanDatabase.UpdateMemberRole
    #[crate::probe::hit]
    pub fn update_member_role(&self, clan_id: i64, steam_id: u64, role_id: i32) -> DbResult<bool> {
        self.update_member("role_id = ?1", &[&role_id], clan_id, steam_id)
    }

    /// port: LocalClanDatabase.UpdateMemberNotes
    #[crate::probe::hit]
    pub fn update_member_notes(&self, clan_id: i64, steam_id: u64, notes: &str, now: i64) -> DbResult<bool> {
        self.update_member("notes = ?1, notes_timestamp = ?2", &[&notes, &self.stamp(now)], clan_id, steam_id)
    }

    /// port: LocalClanDatabase.DeleteMember
    #[crate::probe::hit]
    pub fn delete_member(&self, clan_id: i64, steam_id: u64) -> DbResult<bool> {
        Ok(self.c().execute("DELETE FROM members WHERE clan_id = ?1 AND user_id = ?2", params![clan_id, sid(steam_id)])? > 0)
    }
}
