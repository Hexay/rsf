//! `FileStorage`: files clients upload (sign paintings, photos, maps), by crc: `sv.files.<save protocol>.db` behind
//! a cache of the last used ones. The server's side is rsf-server's `entity::file_storage`.

use std::sync::Arc;

/// `FileStorage.Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Png = 0,
    Jpg = 1,
    Ogg = 2,
    Sculpt = 3,
}

/// `_cache`'s capacity.
const CACHE_CAPACITY: usize = 1000;

/// port: FileStorage.GetCRC — Ionic.Crc.CRC32 (reflected 0xEDB88320, not bit-reversed) over the
/// bytes, then the type byte; what `Store` returns.
pub fn crc(data: &[u8], kind: Kind) -> u32 {
    crc32(data.iter().chain(&[kind as u8]).copied())
}

/// `sv.files.db`, the store's SQLite side.
pub trait FileDb: Send + Sync {
    /// `DELETE FROM data WHERE entid = ?`
    fn delete_by_entity(&mut self, ent: u64);
    /// `DELETE FROM data WHERE crc = ? AND filetype = ? AND entid = ?`
    fn delete(&mut self, crc: u32, kind: u8, ent: u64);
    /// `DELETE FROM data WHERE crc = ? AND filetype = ? AND entid = ? AND part = ?`
    fn delete_exact(&mut self, crc: u32, kind: u8, ent: u64, part: u32);
    /// `DELETE FROM data WHERE entid = ? AND part = ?`
    fn delete_part(&mut self, ent: u64, part: u32);
    /// `UPDATE data SET entid = ? WHERE entid = ?`
    fn reassign(&mut self, from: u64, to: u64);
    /// `INSERT OR REPLACE INTO data ( crc, data, entid, filetype, part )`
    fn insert_or_replace(&mut self, crc: u32, data: &[u8], ent: u64, kind: Kind, part: u32);
    /// `SELECT data FROM data WHERE crc = ? AND filetype = ? AND entid = ? AND part = ? LIMIT 1`
    fn select(&mut self, crc: u32, kind: u8, ent: u64, part: u32) -> Option<Vec<u8>>;
}

/// `FileStorage.CacheData` and its key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cached {
    pub crc: u32,
    pub ent: u64,
    pub part: u32,
    pub data: Arc<[u8]>,
}

/// `FileStorage.server`: `db` (null until opened) and `_cache`, most recently used first.
#[derive(Default)]
pub struct FileStorage {
    pub db: Option<Box<dyn FileDb>>,
    pub cache: Vec<Cached>,
}

impl FileStorage {
    /// `_cache.Remove(crc); _cache.Add(crc, …)`: a full cache drops its last entry.
    fn cache_front(&mut self, entry: Cached) {
        self.cache.retain(|c| c.crc != entry.crc);
        self.cache.truncate(CACHE_CAPACITY - 1);
        self.cache.insert(0, entry);
    }
}

/// port: FileStorage.Store — the row (when the db is open), then the crc's cache entry replaced.
pub fn store(fs: &mut FileStorage, data: &[u8], kind: Kind, ent: u64, num_id: u32) -> u32 {
    let crc = crc(data, kind);
    if let Some(db) = fs.db.as_mut() {
        db.insert_or_replace(crc, data, ent, kind, num_id);
    }
    fs.cache_front(Cached { crc, ent, part: num_id, data: data.into() });
    crc
}

/// port: FileStorage.Get — a cached crc answers whatever its type, entity and part; a row found in the db is cached as part 0.
pub fn get(fs: &mut FileStorage, crc: u32, kind: u8, ent: u64, num_id: u32) -> Option<Arc<[u8]>> {
    if let Some(i) = fs.cache.iter().position(|c| c.crc == crc) {
        fs.cache[..=i].rotate_right(1);
        return Some(Arc::clone(&fs.cache[0].data));
    }
    let data: Arc<[u8]> = fs.db.as_mut()?.select(crc, kind, ent, num_id)?.into();
    fs.cache_front(Cached { crc, ent, part: 0, data: Arc::clone(&data) });
    Some(data)
}

/// port: FileStorage.Remove
pub fn remove(fs: &mut FileStorage, crc: u32, kind: Kind, ent: u64) {
    if let Some(db) = fs.db.as_mut() {
        db.delete(crc, kind as u8, ent);
    }
    fs.cache.retain(|c| c.crc != crc);
}

/// port: FileStorage.RemoveExact — the cache entry goes whatever its entity and part.
pub fn remove_exact(fs: &mut FileStorage, crc: u32, kind: Kind, ent: u64, num_id: u32) {
    if let Some(db) = fs.db.as_mut() {
        db.delete_exact(crc, kind as u8, ent, num_id);
    }
    fs.cache.retain(|c| c.crc != crc);
}

/// port: FileStorage.RemoveEntityNum
pub fn remove_entity_num(fs: &mut FileStorage, ent: u64, num_id: u32) {
    if let Some(db) = fs.db.as_mut() {
        db.delete_part(ent, num_id);
    }
    fs.cache.retain(|c| (c.ent, c.part) != (ent, num_id));
}

/// port: FileStorage.RemoveAllByEntity
pub fn remove_all_by_entity(fs: &mut FileStorage, ent: u64) {
    if let Some(db) = fs.db.as_mut() {
        db.delete_by_entity(ent);
    }
    fs.cache.retain(|c| c.ent != ent);
}

/// port: FileStorage.ReassignEntityId — the rows only: a cached file keeps its old entity, whose removal drops it from the cache.
pub fn reassign_entity_id(fs: &mut FileStorage, from: u64, to: u64) {
    if let Some(db) = fs.db.as_mut() {
        db.reassign(from, to);
    }
}

fn crc32(bytes: impl Iterator<Item = u8>) -> u32 {
    let mut r = 0xFFFF_FFFFu32;
    for b in bytes {
        r ^= b as u32;
        for _ in 0..8 {
            r = if r & 1 != 0 { (r >> 1) ^ 0xEDB8_8320 } else { r >> 1 };
        }
    }
    !r
}

#[cfg(test)]
#[path = "file_storage_tests.rs"]
mod tests;
