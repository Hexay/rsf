//! `FileStorage.server` (`rsf_deploy::file_storage`), kept in [`FileRequests`]: its cache, and `sv.files.289.db` beside
//! the cfg folder. Without a cfg folder (replays, tests, `rsf.cfgdir none`) or inside a game install the db is in memory.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bevy_ecs::prelude::*;
use rsf_deploy::file_storage::{self as files, FileDb, FileStorage, Kind};
use rusqlite::{Connection, OptionalExtension, params};

use super::Networkable;
use super::file_request::FileRequests;
use crate::config::ServerConfig;

const DB_NAME: &str = "sv.files.289.db";
const TABLES: &str = "CREATE TABLE IF NOT EXISTS data ( crc INTEGER PRIMARY KEY, data BLOB, updated INTEGER, entid INTEGER, \
                      filetype INTEGER, part INTEGER ); CREATE INDEX IF NOT EXISTS entindex ON data ( entid );";

/// A `Mutex` only so the resource is `Sync`: the sim thread alone uses it.
pub struct SqliteFiles(Mutex<Connection>);

impl SqliteFiles {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn memory() -> rusqlite::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(c: Connection) -> rusqlite::Result<Self> {
        c.execute_batch(TABLES)?;
        Ok(Self(Mutex::new(c)))
    }

    fn with<R: Default>(&mut self, f: impl FnOnce(&mut Connection) -> rusqlite::Result<R>) -> R {
        let c = self.0.get_mut().unwrap_or_else(std::sync::PoisonError::into_inner);
        f(c).unwrap_or_else(|e| {
            tracing::error!("{DB_NAME}: {e}");
            R::default()
        })
    }
}

/// `uint` and `ulong` keys are bound as their signed bits.
fn int(v: u32) -> i32 {
    v.cast_signed()
}

impl FileDb for SqliteFiles {
    fn delete_by_entity(&mut self, ent: u64) {
        self.with(|c| c.execute("DELETE FROM data WHERE entid = ?", params![ent.cast_signed()]));
    }

    fn delete(&mut self, crc: u32, kind: u8, ent: u64) {
        self.with(|c| {
            c.execute("DELETE FROM data WHERE crc = ? AND filetype = ? AND entid = ?", params![int(crc), kind, ent.cast_signed()])
        });
    }

    fn delete_exact(&mut self, crc: u32, kind: u8, ent: u64, part: u32) {
        self.with(|c| {
            c.execute(
                "DELETE FROM data WHERE crc = ? AND filetype = ? AND entid = ? AND part = ?",
                params![int(crc), kind, ent.cast_signed(), int(part)],
            )
        });
    }

    fn delete_part(&mut self, ent: u64, part: u32) {
        self.with(|c| c.execute("DELETE FROM data WHERE entid = ? AND part = ?", params![ent.cast_signed(), int(part)]));
    }

    fn reassign(&mut self, from: u64, to: u64) {
        self.with(|c| c.execute("UPDATE data SET entid = ? WHERE entid = ?", params![to.cast_signed(), from.cast_signed()]));
    }

    fn insert_or_replace(&mut self, crc: u32, data: &[u8], ent: u64, kind: Kind, part: u32) {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO data ( crc, data, entid, filetype, part ) VALUES ( ?, ?, ?, ?, ? )",
                params![int(crc), data, ent.cast_signed(), kind as u8, int(part)],
            )
        });
    }

    fn select(&mut self, crc: u32, kind: u8, ent: u64, part: u32) -> Option<Vec<u8>> {
        self.with(|c| {
            c.query_row(
                "SELECT data FROM data WHERE crc = ? AND filetype = ? AND entid = ? AND part = ? LIMIT 1",
                params![int(crc), kind, ent.cast_signed(), int(part)],
                |r| r.get(0),
            )
            .optional()
        })
    }
}

fn path(world: &World) -> Option<PathBuf> {
    let cfg = world.get_resource::<ServerConfig>()?.cfg_dir.clone()?;
    crate::config::install::outside(cfg.parent().map(|root| root.join(DB_NAME)), "uploaded files")
}

/// The store, its db opened on first use.
fn storage(world: &mut World) -> Mut<'_, FileStorage> {
    if !world.get_resource_or_init::<FileRequests>().db_tried {
        let path = path(world);
        let db = match path.as_deref().map_or_else(SqliteFiles::memory, SqliteFiles::open) {
            Ok(db) => Some(Box::new(db) as Box<dyn FileDb>),
            Err(e) => {
                tracing::error!("{DB_NAME} ({path:?}): {e}");
                None
            }
        };
        let mut r = world.resource_mut::<FileRequests>();
        r.db_tried = true;
        r.files.db = db;
    }
    world.resource_mut::<FileRequests>().map_unchanged(|r| &mut r.files)
}

fn net_id(world: &World, e: Entity) -> u64 {
    world.get::<Networkable>(e).map_or(0, |n| n.id.0)
}

/// `FileStorage.server.Store(data, type, e.net.ID, part)`: the file's crc.
pub fn store(world: &mut World, e: Entity, data: &[u8], kind: Kind, part: u32) -> u32 {
    let ent = net_id(world, e);
    files::store(&mut storage(world), data, kind, ent, part)
}

/// `FileStorage.server.Get(crc, type, e.net.ID, part)`
pub fn get(world: &mut World, e: Entity, crc: u32, kind: u8, part: u32) -> Option<Arc<[u8]>> {
    let ent = net_id(world, e);
    files::get(&mut storage(world), crc, kind, ent, part)
}

/// An image slot's new crc: its `old` file removed (`RemoveExact`), then `new` stored; 0 without one.
pub fn replace(world: &mut World, e: Entity, old: u32, new: Option<&[u8]>, kind: Kind, part: u32) -> u32 {
    if old != 0 {
        let ent = net_id(world, e);
        files::remove_exact(&mut storage(world), old, kind, ent, part);
    }
    new.map_or(0, |data| store(world, e, data, kind, part))
}

/// `FileStorage.server.RemoveEntityNum(e.net.ID, part)`
pub fn remove_entity_num(world: &mut World, e: Entity, part: u32) {
    let ent = net_id(world, e);
    files::remove_entity_num(&mut storage(world), ent, part);
}

/// `FileStorage.server.RemoveAllByEntity(e.net.ID)`
pub fn remove_all_by_entity(world: &mut World, e: Entity) {
    let ent = net_id(world, e);
    files::remove_all_by_entity(&mut storage(world), ent);
}

/// `FileStorage.server.ReassignEntityId(from.net.ID, to.net.ID)`
pub fn reassign_entity_id(world: &mut World, from: Entity, to: Entity) {
    let (from, to) = (net_id(world, from), net_id(world, to));
    files::reassign_entity_id(&mut storage(world), from, to);
}

/// Classes whose `DoServerDestroy` removes the entity's files.
const OWN_FILES: &[&str] = &["PhotoEntity", "SignContent", "Signage", "CarvablePumpkin", "PhotoFrame", "WantedPoster"];

/// port: PhotoEntity.DoServerDestroy — its files go with it, as those of [`OWN_FILES`] do.
#[crate::probe::hit]
pub fn do_server_destroy(world: &mut World, e: Entity) {
    if OWN_FILES.iter().any(|c| crate::deployable::ctx::is(world, e, c)) {
        remove_all_by_entity(world, e);
    }
}
