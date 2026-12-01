//! FileStorage's id of a stored file, `Store` and the per-entity removal. The server keeps no store
//! (sv.files.db, `Get`): docs/server/DEPLOYABLES.md § Signs.

/// `FileStorage.Type`.
#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Kind {
    Png = 0,
    Jpg = 1,
    Ogg = 2,
    Sculpt = 3,
}

/// port: FileStorage.GetCRC — Ionic.Crc.CRC32 (reflected 0xEDB88320, not bit-reversed) over the
/// bytes, then the type byte; what `Store` returns.
pub fn crc(data: &[u8], kind: Kind) -> u32 {
    crc32(data.iter().chain(&[kind as u8]).copied())
}

/// `sv.files.db`, the store's SQLite side.
pub trait FileDb {
    /// `DELETE FROM data WHERE entid = ?`
    fn delete_by_entity(&mut self, ent: u64);
    /// `INSERT OR REPLACE INTO data ( crc, data, entid, filetype, part )`
    fn insert_or_replace(&mut self, crc: u32, data: &[u8], ent: u64, kind: Kind, part: u32);
}

/// `FileStorage.server`: `db` (null until opened) and `_cache`'s keys with their `entityID`.
#[derive(Default)]
pub struct FileStorage {
    pub db: Option<Box<dyn FileDb>>,
    pub cache: Vec<(u32, u64)>,
}

/// port: FileStorage.Store — the row (when the db is open), then the crc's cache entry replaced.
pub fn store(fs: &mut FileStorage, data: &[u8], kind: Kind, ent: u64, num_id: u32) -> u32 {
    let crc = crc(data, kind);
    if let Some(db) = fs.db.as_mut() {
        db.insert_or_replace(crc, data, ent, kind, num_id);
    }
    fs.cache.retain(|(k, _)| *k != crc);
    fs.cache.push((crc, ent));
    crc
}

/// port: FileStorage.RemoveAllByEntity
pub fn remove_all_by_entity(fs: &mut FileStorage, ent: u64) {
    if let Some(db) = fs.db.as_mut() {
        db.delete_by_entity(ent);
    }
    let keys: Vec<u32> = fs.cache.iter().filter(|(_, e)| *e == ent).map(|(k, _)| *k).collect();
    for key in keys {
        fs.cache.retain(|(k, _)| *k != key);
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
mod tests {
    use super::*;

    #[test]
    fn crc32_check_value_and_type_suffix() {
        assert_eq!(crc32(b"123456789".iter().copied()), 0xCBF4_3926);
        assert_eq!(crc(b"ab", Kind::Jpg), crc32([b'a', b'b', 1].into_iter()));
    }

    struct Db(std::rc::Rc<std::cell::RefCell<Vec<u64>>>);

    impl FileDb for Db {
        fn delete_by_entity(&mut self, ent: u64) {
            self.0.borrow_mut().push(ent);
        }

        fn insert_or_replace(&mut self, crc: u32, _data: &[u8], ent: u64, _kind: Kind, part: u32) {
            self.0.borrow_mut().extend([u64::from(crc), ent, u64::from(part)]);
        }
    }

    #[test]
    fn store_returns_crc_and_replaces_its_cache_entry() {
        let log = std::rc::Rc::default();
        let mut fs = FileStorage { db: Some(Box::new(Db(std::rc::Rc::clone(&log)))), cache: vec![(9, 1)] };
        let a = store(&mut fs, b"x", Kind::Png, 7, 2);
        assert_eq!(a, crc(b"x", Kind::Png));
        assert_eq!(store(&mut fs, b"x", Kind::Png, 8, 0), a);
        assert_eq!(fs.cache, vec![(9, 1), (a, 8)]);
        assert_eq!(log.borrow()[..3], [u64::from(a), 7, 2]);
    }

    #[test]
    fn remove_all_by_entity_drops_that_entitys_cache_and_rows() {
        let mut fs = FileStorage { db: None, cache: vec![(1, 7), (2, 8), (3, 7)] };
        remove_all_by_entity(&mut fs, 7);
        assert_eq!(fs.cache, vec![(2, 8)]);
        let log = std::rc::Rc::default();
        fs.db = Some(Box::new(Db(std::rc::Rc::clone(&log))));
        remove_all_by_entity(&mut fs, 8);
        assert!(fs.cache.is_empty());
        assert_eq!(*log.borrow(), vec![8]);
    }
}
