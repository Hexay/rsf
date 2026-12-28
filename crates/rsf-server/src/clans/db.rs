//! port: LocalClanDatabase (Rust.Clans.Local) — the clans, members, invites and logs tables of
//! `clans.289.db`, the file vanilla keeps beside the save. Same tables and orderings as vanilla's,
//! so ids, list order and the file itself match; members and logs: `db_members`; roles, score and
//! the schema: `db_roles`.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, OptionalExtension, Row, params};

use super::model::{ClanData, Invitation, Invite, LeaderboardEntry};

pub type DbResult<T> = rusqlite::Result<T>;

/// SQLite's extended result codes the backend turns into clan results.
pub const CONSTRAINT_UNIQUE: i32 = 2067;
pub const CONSTRAINT_FOREIGNKEY: i32 = 787;
pub const CONSTRAINT_TRIGGER: i32 = 1811;

pub fn constraint(e: &rusqlite::Error) -> Option<i32> {
    match e {
        rusqlite::Error::SqliteFailure(f, _) => Some(f.extended_code),
        _ => None,
    }
}

/// The connection (`Database`) and vanilla's recorded stamps; each a `Mutex` only so the resource is `Sync` —
/// the sim thread alone uses them.
pub struct Db(Mutex<Connection>, Mutex<Stamps>);

/// Vanilla's `ClanUtility.Timestamp` reads of a replayed window: (`Time.time`, Unix ms), in order. Empty in live play.
#[derive(Default)]
pub struct Stamps {
    pub recorded: Option<VecDeque<(f32, i64)>>,
    /// `Time.time` of the running op.
    pub time: f32,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Db")
    }
}

/// Facepunch.Sqlite's `Database.Open(path, fastMode: true)`.
pub const FAST_MODE: &str = "PRAGMA locking_mode = EXCLUSIVE; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;";

/// steamids and other `ulong`s are bound as their `long` bits, as Facepunch.Sqlite does.
pub fn sid(v: u64) -> i64 {
    v as i64
}

pub(super) fn get_u64(r: &Row, i: usize) -> rusqlite::Result<u64> {
    Ok(r.get::<_, Option<i64>>(i)?.unwrap_or(0) as u64)
}

pub(super) fn get_i64(r: &Row, i: usize) -> rusqlite::Result<i64> {
    Ok(r.get::<_, Option<i64>>(i)?.unwrap_or(0))
}

impl Db {
    /// port: LocalClanDatabase.Open — `Database.Open(path, fastMode)` then the tables.
    #[crate::probe::hit]
    pub fn open(path: &Path) -> DbResult<Self> {
        let c = Connection::open(path)?;
        c.execute_batch(FAST_MODE)?;
        Self::init(c)
    }

    /// In memory, optionally a copy of a vanilla `clans.289.db` (`rsf.clans.seed`).
    pub fn memory(seed: Option<&Path>) -> DbResult<Self> {
        let mut c = Connection::open_in_memory()?;
        if let Some(p) = seed {
            // Read-only: the seed (and its -wal) stay as recorded.
            let src = Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            rusqlite::backup::Backup::new(&src, &mut c)?.run_to_completion(64, std::time::Duration::ZERO, None)?;
        }
        Self::init(c)
    }

    fn init(c: Connection) -> DbResult<Self> {
        c.execute_batch("PRAGMA foreign_keys = ON;")?;
        super::db_roles::create_tables(&c)?;
        Ok(Self(Mutex::new(c), Mutex::default()))
    }

    pub fn stamps(&self) -> MutexGuard<'_, Stamps> {
        self.1.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// port: ClanUtility.Timestamp — read once per statement: vanilla's own value where recorded, else `now`.
    #[crate::probe::hit]
    pub(super) fn stamp(&self, now: i64) -> i64 {
        let mut s = self.stamps();
        let time = s.time;
        let Some(q) = s.recorded.as_mut() else { return now };
        let i = q.iter().position(|(t, _)| (t - time).abs() <= crate::clocks::reads::CALL_REACH);
        i.and_then(|i| q.remove(i)).map_or(now, |(_, ms)| ms)
    }

    pub fn c(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn begin(&self) -> DbResult<()> {
        self.c().execute_batch("BEGIN")
    }
    pub fn commit(&self) -> DbResult<()> {
        self.c().execute_batch("COMMIT")
    }
    /// A failed rollback (no transaction open) is ignored, as vanilla's.
    pub fn rollback(&self) {
        let _ = self.c().execute_batch("ROLLBACK");
    }

    /// port: LocalClanDatabase.CreateClan — `name_normalized` (lower-cased, NFKC) is unique among
    /// live clans.
    #[crate::probe::hit]
    pub fn create_clan(&self, name: &str, creator: u64, now: i64) -> DbResult<Option<i64>> {
        use unicode_normalization::UnicodeNormalization;
        let normalized: String = name.to_lowercase().nfkc().collect();
        let id: i64 = self.c().query_row(
            "INSERT INTO clans (name, name_normalized, created, creator) VALUES (?1, ?2, ?3, ?4) RETURNING clan_id",
            params![name, normalized, self.stamp(now), sid(creator)],
            |r| r.get(0),
        )?;
        Ok((id > 0).then_some(id))
    }

    /// port: LocalClanDatabase.ReadClan
    #[crate::probe::hit]
    pub fn read_clan(&self, clan_id: i64) -> DbResult<Option<ClanData>> {
        self.c()
            .query_row(
                "SELECT name, created, creator, motd, motd_timestamp, motd_author, logo, color, score
                 FROM clans WHERE clan_id = ?1 AND deleted IS NULL",
                [clan_id],
                |r| {
                    Ok(ClanData {
                        name: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        created: get_i64(r, 1)?,
                        creator: get_u64(r, 2)?,
                        motd: r.get(3)?,
                        motd_timestamp: get_i64(r, 4)?,
                        motd_author: get_u64(r, 5)?,
                        logo: r.get(6)?,
                        color: get_i64(r, 7)? as i32,
                        score: get_i64(r, 8)?,
                    })
                },
            )
            .optional()
    }

    /// `UPDATE clans … WHERE clan_id = ? AND deleted IS NULL`; whether a row changed.
    fn update_clan(&self, set: &str, values: &[&dyn rusqlite::ToSql], clan_id: i64) -> DbResult<bool> {
        let sql = format!("UPDATE clans SET {set} WHERE clan_id = ?{} AND deleted IS NULL", values.len() + 1);
        let mut all: Vec<&dyn rusqlite::ToSql> = values.to_vec();
        all.push(&clan_id);
        Ok(self.c().execute(&sql, all.as_slice())? > 0)
    }

    /// port: LocalClanDatabase.UpdateClanMotd
    #[crate::probe::hit]
    pub fn update_motd(&self, clan_id: i64, motd: &str, author: u64, now: i64) -> DbResult<bool> {
        self.update_clan("motd = ?1, motd_timestamp = ?2, motd_author = ?3", &[&motd, &self.stamp(now), &sid(author)], clan_id)
    }

    /// port: LocalClanDatabase.UpdateClanLogo
    #[crate::probe::hit]
    pub fn update_logo(&self, clan_id: i64, logo: &[u8], now: i64) -> DbResult<bool> {
        self.update_clan("logo = ?1, logo_timestamp = ?2", &[&logo, &self.stamp(now)], clan_id)
    }

    /// port: LocalClanDatabase.UpdateClanColor
    #[crate::probe::hit]
    pub fn update_color(&self, clan_id: i64, color: i32) -> DbResult<bool> {
        self.update_clan("color = ?1", &[&color], clan_id)
    }

    /// port: LocalClanDatabase.DeleteClan — marked deleted; its members and invites go.
    #[crate::probe::hit]
    pub fn delete_clan(&self, clan_id: i64, now: i64) -> DbResult<bool> {
        self.begin()?;
        if !self.update_clan("deleted = ?1", &[&self.stamp(now)], clan_id)? {
            self.rollback();
            return Ok(false);
        }
        self.c().execute("DELETE FROM members WHERE clan_id = ?1", [clan_id])?;
        self.c().execute("DELETE FROM invites WHERE clan_id = ?1", [clan_id])?;
        self.commit()?;
        Ok(true)
    }

    /// port: LocalClanDatabase.FindClanByMember
    #[crate::probe::hit]
    pub fn find_clan_by_member(&self, steam_id: u64) -> DbResult<Option<i64>> {
        let id: Option<i64> =
            self.c().query_row("SELECT clan_id FROM members WHERE user_id = ?1", [sid(steam_id)], |r| r.get(0)).optional()?;
        Ok(id.filter(|&id| id > 0))
    }

    /// port: LocalClanDatabase.ListTopClans
    #[crate::probe::hit]
    pub fn list_top_clans(&self, limit: i64) -> DbResult<Vec<LeaderboardEntry>> {
        let c = self.c();
        let mut s = c.prepare("SELECT clan_id, name, score FROM clans WHERE deleted IS NULL ORDER BY score DESC LIMIT ?1")?;
        let rows = s.query_map([limit.clamp(10, 100)], |r| {
            Ok(LeaderboardEntry { clan_id: get_i64(r, 0)?, name: r.get(1)?, score: get_i64(r, 2)? })
        })?;
        rows.collect()
    }

    /// port: LocalClanDatabase.CreateInvite — not for someone already in a clan.
    #[crate::probe::hit]
    pub fn create_invite(&self, clan_id: i64, steam_id: u64, recruiter: u64, now: i64) -> DbResult<bool> {
        let n = self.c().execute(
            "INSERT OR IGNORE INTO invites (clan_id, user_id, recruiter, timestamp)
             SELECT ?1, ?2, ?3, ?4 FROM (SELECT 1) WHERE NOT EXISTS (SELECT * FROM members m WHERE m.user_id = ?2)",
            params![clan_id, sid(steam_id), sid(recruiter), self.stamp(now)],
        )?;
        Ok(n > 0)
    }

    /// port: LocalClanDatabase.AcceptInvite
    #[crate::probe::hit]
    pub fn accept_invite(&self, clan_id: i64, steam_id: u64, now: i64) -> DbResult<bool> {
        self.begin()?;
        let r = self.delete_invite(clan_id, steam_id).and_then(|ok| Ok(ok && self.create_member_lowest(clan_id, steam_id, now)?));
        match r {
            Ok(true) => self.commit().map(|_| true),
            Ok(false) => {
                self.rollback();
                Ok(false)
            }
            Err(e) => {
                self.rollback();
                Err(e)
            }
        }
    }

    /// port: LocalClanDatabase.ListInvites
    #[crate::probe::hit]
    pub fn list_invites(&self, clan_id: i64) -> DbResult<Vec<Invite>> {
        let c = self.c();
        let mut s = c.prepare("SELECT user_id, recruiter, timestamp FROM invites WHERE clan_id = ?1 ORDER BY timestamp ASC")?;
        let rows = s.query_map([clan_id], |r| {
            Ok(Invite { steam_id: get_u64(r, 0)?, recruiter: get_u64(r, 1)?, timestamp: get_i64(r, 2)? })
        })?;
        rows.collect()
    }

    /// port: LocalClanDatabase.ListInvitationsForPlayer
    #[crate::probe::hit]
    pub fn list_invitations(&self, steam_id: u64) -> DbResult<Vec<Invitation>> {
        let c = self.c();
        let mut s = c.prepare("SELECT clan_id, recruiter, timestamp FROM invites WHERE user_id = ?1 ORDER BY timestamp ASC")?;
        let rows = s.query_map([sid(steam_id)], |r| {
            Ok(Invitation { clan_id: get_i64(r, 0)?, recruiter: get_u64(r, 1)?, timestamp: get_i64(r, 2)? })
        })?;
        rows.collect()
    }

    /// port: LocalClanDatabase.DeleteInvite
    #[crate::probe::hit]
    pub fn delete_invite(&self, clan_id: i64, steam_id: u64) -> DbResult<bool> {
        Ok(self.c().execute("DELETE FROM invites WHERE clan_id = ?1 AND user_id = ?2", params![clan_id, sid(steam_id)])? > 0)
    }
}
