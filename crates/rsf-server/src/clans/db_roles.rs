//! port: LocalClanDatabase — the schema (vanilla's tables, so a vanilla `clans.289.db` opens
//! here and ours opens in vanilla), the roles table and the score events.

use rusqlite::{Connection, OptionalExtension, Row, params};

use super::db::{Db, DbResult};
use super::model::{Role, ScoreEvent};

/// port: LocalClanDatabase.CreateClansTable
/// port: LocalClanDatabase.CreateRolesTable
/// port: LocalClanDatabase.CreateMembersTable
/// port: LocalClanDatabase.CreateInvitesTable
/// port: LocalClanDatabase.CreateLogsTable
/// port: LocalClanDatabase.CreateScoreEventsTable
#[crate::probe::hit]
pub fn create_tables(c: &Connection) -> DbResult<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS clans (
            clan_id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, name TEXT NOT NULL,
            name_normalized TEXT NOT NULL, created INTEGER NOT NULL, deleted INTEGER NULL,
            creator INTEGER NOT NULL, motd TEXT, motd_timestamp INTEGER, motd_author INTEGER,
            logo BLOB, logo_timestamp INTEGER, color INTEGER, score INTEGER NOT NULL DEFAULT 0);
        CREATE UNIQUE INDEX IF NOT EXISTS clans_name_normalized ON clans (name_normalized) WHERE deleted IS NULL;
        CREATE INDEX IF NOT EXISTS clans_score ON clans (score DESC) WHERE deleted IS NULL;
        CREATE TABLE IF NOT EXISTS roles (
            clan_id INTEGER NOT NULL, role_id INTEGER NOT NULL, rank INTEGER NOT NULL, name TEXT NOT NULL,
            can_set_motd BOOLEAN NOT NULL DEFAULT FALSE, can_set_logo BOOLEAN NOT NULL DEFAULT FALSE,
            can_invite BOOLEAN NOT NULL DEFAULT FALSE, can_kick BOOLEAN NOT NULL DEFAULT FALSE,
            can_promote BOOLEAN NOT NULL DEFAULT FALSE, can_demote BOOLEAN NOT NULL DEFAULT FALSE,
            can_set_player_notes BOOLEAN NOT NULL DEFAULT FALSE, can_access_logs BOOLEAN NOT NULL DEFAULT FALSE,
            can_access_score_events BOOLEAN NOT NULL DEFAULT FALSE,
            PRIMARY KEY (clan_id, role_id),
            FOREIGN KEY (clan_id) REFERENCES clans (clan_id) ON DELETE CASCADE,
            UNIQUE (clan_id, name)) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS members (
            clan_id INTEGER NOT NULL, user_id INTEGER NOT NULL, role_id INTEGER NOT NULL,
            joined INTEGER NOT NULL, seen INTEGER NOT NULL, notes TEXT, notes_timestamp INTEGER,
            PRIMARY KEY (clan_id, user_id), UNIQUE (user_id),
            FOREIGN KEY (clan_id) REFERENCES clans (clan_id) ON DELETE CASCADE,
            FOREIGN KEY (clan_id, role_id) REFERENCES roles (clan_id, role_id) ON UPDATE CASCADE ON DELETE RESTRICT
        ) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS invites (
            clan_id INTEGER NOT NULL, user_id INTEGER NOT NULL, recruiter INTEGER NOT NULL,
            timestamp INTEGER NOT NULL, PRIMARY KEY (clan_id, user_id),
            FOREIGN KEY (clan_id) REFERENCES clans (clan_id) ON DELETE CASCADE) WITHOUT ROWID;
        CREATE INDEX IF NOT EXISTS invites_player ON invites (user_id);
        CREATE TABLE IF NOT EXISTS logs (
            clan_id INTEGER NOT NULL, timestamp INTEGER NOT NULL, event TEXT NOT NULL,
            arg1 TEXT, arg2 TEXT, arg3 TEXT, arg4 TEXT,
            FOREIGN KEY (clan_id) REFERENCES clans (clan_id) ON DELETE CASCADE);
        CREATE INDEX IF NOT EXISTS logs_ordered ON logs (clan_id, timestamp DESC);
        CREATE TABLE IF NOT EXISTS score_events (
            clan_id INTEGER NOT NULL, timestamp INTEGER NOT NULL, type INTEGER NOT NULL,
            score INTEGER NOT NULL, multiplier INTEGER NOT NULL, user_id INTEGER, other_user_id INTEGER,
            other_clan_id INTEGER, arg1 TEXT, arg2 TEXT,
            FOREIGN KEY (clan_id) REFERENCES clans (clan_id) ON DELETE CASCADE);
        -- Gotcha: vanilla's score index is on logs, under this name.
        CREATE INDEX IF NOT EXISTS score_events_ordered ON logs (clan_id, timestamp DESC);",
    )
}

const ROLE_COLUMNS: &str = "can_set_motd, can_set_logo, can_invite, can_kick, can_promote, can_demote, \
     can_set_player_notes, can_access_logs, can_access_score_events";

fn flags(r: &Role) -> [bool; 9] {
    [
        r.can_set_motd,
        r.can_set_logo,
        r.can_invite,
        r.can_kick,
        r.can_promote,
        r.can_demote,
        r.can_set_player_notes,
        r.can_access_logs,
        r.can_access_score_events,
    ]
}

fn role_row(r: &Row) -> rusqlite::Result<Role> {
    let f = |i: usize| r.get::<_, bool>(i);
    Ok(Role {
        role_id: r.get(0)?,
        rank: r.get(1)?,
        name: r.get(2)?,
        can_set_motd: f(3)?,
        can_set_logo: f(4)?,
        can_invite: f(5)?,
        can_kick: f(6)?,
        can_promote: f(7)?,
        can_demote: f(8)?,
        can_set_player_notes: f(9)?,
        can_access_logs: f(10)?,
        can_access_score_events: f(11)?,
    })
}

impl Db {
    /// port: LocalClanDatabase.CreateRole — the next role id and the next (lowest) rank.
    #[crate::probe::hit]
    pub fn create_role(&self, clan_id: i64, role: &Role) -> DbResult<Option<i32>> {
        let f = flags(role);
        let sql = format!(
            "WITH next AS (SELECT COALESCE(MAX(role_id), 0) + 1 AS role_id, COALESCE(MAX(rank), 0) + 1 AS rank
                           FROM roles r WHERE r.clan_id = ?1)
             INSERT INTO roles (clan_id, role_id, rank, name, {ROLE_COLUMNS})
             SELECT ?1, next.role_id, next.rank, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11 FROM next WHERE 1
             RETURNING role_id"
        );
        let id: Option<i32> = self
            .c()
            .query_row(&sql, params![clan_id, role.name, f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7], f[8]], |r| r.get(0))
            .optional()?;
        Ok(id.filter(|&id| id > 0))
    }

    /// port: LocalClanDatabase.ListRoles — by rank.
    #[crate::probe::hit]
    pub fn list_roles(&self, clan_id: i64) -> DbResult<Vec<Role>> {
        let c = self.c();
        let mut s = c.prepare(&format!(
            "SELECT role_id, rank, name, {ROLE_COLUMNS} FROM roles WHERE clan_id = ?1 ORDER BY rank ASC, role_id ASC"
        ))?;
        let rows = s.query_map([clan_id], role_row)?;
        rows.collect()
    }

    /// port: LocalClanDatabase.UpdateRole — name and permissions.
    #[crate::probe::hit]
    pub fn update_role(&self, clan_id: i64, role: &Role) -> DbResult<bool> {
        let f = flags(role);
        let n = self.c().execute(
            "UPDATE roles SET name = ?3, can_set_motd = ?4, can_set_logo = ?5, can_invite = ?6, can_kick = ?7,
                can_promote = ?8, can_demote = ?9, can_set_player_notes = ?10, can_access_logs = ?11,
                can_access_score_events = ?12
             WHERE clan_id = ?1 AND role_id = ?2",
            params![clan_id, role.role_id, role.name, f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7], f[8]],
        )?;
        Ok(n > 0)
    }

    /// port: LocalClanDatabase.UpdateRoleName
    #[crate::probe::hit]
    pub fn update_role_name(&self, clan_id: i64, role_id: i32, name: &str) -> DbResult<bool> {
        let n = self.c().execute(
            "UPDATE OR IGNORE roles SET name = ?3 WHERE clan_id = ?1 AND role_id = ?2",
            params![clan_id, role_id, name],
        )?;
        Ok(n > 0)
    }

    fn role_rank(&self, clan_id: i64, role_id: i32) -> DbResult<i32> {
        let rank: Option<i32> = self
            .c()
            .query_row("SELECT rank FROM roles WHERE clan_id = ?1 AND role_id = ?2", params![clan_id, role_id], |r| r.get(0))
            .optional()?;
        Ok(rank.unwrap_or(0))
    }

    fn set_role_rank(&self, clan_id: i64, role_id: i32, rank: i32) -> DbResult<bool> {
        let n = self.c().execute(
            "UPDATE OR IGNORE roles SET rank = ?3 WHERE clan_id = ?1 AND role_id = ?2",
            params![clan_id, role_id, rank],
        )?;
        Ok(n == 1)
    }

    /// port: LocalClanDatabase.SwapRoleRanks
    #[crate::probe::hit]
    pub fn swap_role_ranks(&self, clan_id: i64, a: i32, b: i32) -> DbResult<bool> {
        self.begin()?;
        let r = (|| {
            let (ra, rb) = (self.role_rank(clan_id, a)?, self.role_rank(clan_id, b)?);
            Ok(ra > 0 && rb > 0 && self.set_role_rank(clan_id, a, rb)? && self.set_role_rank(clan_id, b, ra)?)
        })();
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

    /// port: LocalClanDatabase.DeleteRole — a role with members fails its foreign key.
    #[crate::probe::hit]
    pub fn delete_role(&self, clan_id: i64, role_id: i32) -> DbResult<bool> {
        Ok(self.c().execute("DELETE FROM roles WHERE clan_id = ?1 AND role_id = ?2", params![clan_id, role_id])? > 0)
    }

    /// port: LocalClanDatabase.ReadClanScore
    #[crate::probe::hit]
    pub fn read_clan_score(&self, clan_id: i64) -> DbResult<i64> {
        let score: Option<i64> = self
            .c()
            .query_row("SELECT score FROM clans WHERE clan_id = ?1 AND deleted IS NULL", [clan_id], |r| r.get(0))
            .optional()?;
        Ok(score.unwrap_or(0))
    }

    /// port: LocalClanDatabase.ReadScoreEvents — newest first.
    #[crate::probe::hit]
    pub fn read_score_events(&self, clan_id: i64, limit: i64) -> DbResult<Vec<ScoreEvent>> {
        let c = self.c();
        let mut s = c.prepare(
            "SELECT timestamp, type, score, multiplier, user_id, other_user_id, other_clan_id, arg1, arg2
             FROM score_events WHERE clan_id = ?1 ORDER BY timestamp DESC LIMIT ?2",
        )?;
        let rows = s.query_map(params![clan_id, limit.clamp(10, 1000)], |r| {
            let n = |i: usize| r.get::<_, Option<i64>>(i).map(|v| v.unwrap_or(0));
            Ok(ScoreEvent {
                timestamp: n(0)?,
                kind: n(1)? as i32,
                score: n(2)? as i32,
                multiplier: n(3)? as i32,
                steam_id: n(4)? as u64,
                other_steam_id: n(5)? as u64,
                other_clan_id: n(6)?,
                args: [r.get(7)?, r.get(8)?],
            })
        })?;
        rows.collect()
    }
}
