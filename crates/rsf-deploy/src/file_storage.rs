//! FileStorage's id of a stored file and its per-entity removal. The store itself (sv.files.db,
//! `Store`, `Get`) is not run: docs/server/DEPLOYABLES.md § Signs.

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
}

/// `FileStorage.server`: `db` (null until opened) and `_cache`'s keys with their `entityID`.
#[derive(Default)]
pub struct FileStorage {
    pub db: Option<Box<dyn FileDb>>,
    pub cache: Vec<(u32, u64)>,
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
