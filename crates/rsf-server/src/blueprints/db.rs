//! port: UserPersistance — `player.blueprints.18.db`, the file vanilla keeps beside the save: one row
//! per user, `info` a PersistantPlayer. Same table, so either server reads the other's file.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rsf_proto::generated::protobuf::PersistantPlayer;
use rsf_proto::{Limits, Message};
use rusqlite::{Connection, OptionalExtension, params};

type Error = Box<dyn std::error::Error + Send + Sync>;

/// `blueprints`; a `Mutex` only so that its owner is `Sync`: the sim thread alone uses it.
pub struct Db(Mutex<Connection>);

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Db")
    }
}

impl Db {
    /// `Database.Open(path)`: its `fastMode` defaults to true.
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let c = Connection::open(path)?;
        c.execute_batch(crate::clans::db::FAST_MODE)?;
        Self::init(c)
    }

    /// In memory, optionally a copy of a vanilla file (`rsf.blueprints.seed`), which is only read.
    pub fn memory(seed: Option<&Path>) -> rusqlite::Result<Self> {
        let mut c = Connection::open_in_memory()?;
        if let Some(p) = seed {
            let src = Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            rusqlite::backup::Backup::new(&src, &mut c)?.run_to_completion(64, std::time::Duration::ZERO, None)?;
        }
        Self::init(c)
    }

    fn init(c: Connection) -> rusqlite::Result<Self> {
        c.execute_batch("CREATE TABLE IF NOT EXISTS data ( userid TEXT PRIMARY KEY, info BLOB, updated INTEGER )")?;
        Ok(Self(Mutex::new(c)))
    }

    fn c(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// port: UserPersistance.FetchFromDatabase — no row, or one that can't be read (logged): an
    /// empty PersistantPlayer.
    #[crate::probe::hit]
    pub fn fetch(&self, userid: u64) -> PersistantPlayer {
        let row = self.read(userid).unwrap_or_else(|e| {
            tracing::error!("Error loading player blueprints: ({e})");
            None
        });
        row.unwrap_or_default()
    }

    fn read(&self, userid: u64) -> Result<Option<PersistantPlayer>, Error> {
        let row: Option<Option<Vec<u8>>> = self
            .c()
            .query_row("SELECT info FROM data WHERE userid = ?1", [crate::clans::db::sid(userid)], |r| r.get(0))
            .optional()?;
        Ok(row.flatten().map(|b| PersistantPlayer::decode(&b, Limits::NONE)).transpose()?)
    }

    /// port: UserPersistance.SetPlayerInfo
    #[crate::probe::hit]
    pub fn set(&self, userid: u64, info: &PersistantPlayer, now: i32) -> Result<(), Error> {
        let sql = "INSERT OR REPLACE INTO data ( userid, info, updated ) VALUES ( ?1, ?2, ?3 )";
        self.c().execute(sql, params![crate::clans::db::sid(userid), info.to_bytes()?, now])?;
        Ok(())
    }
}
