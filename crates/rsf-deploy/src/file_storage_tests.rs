use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::*;

#[test]
fn crc32_check_value_and_type_suffix() {
    assert_eq!(crc32(b"123456789".iter().copied()), 0xCBF4_3926);
    assert_eq!(crc(b"ab", Kind::Jpg), crc32([b'a', b'b', 1].into_iter()));
}

type Row = (u32, u8, u64, u32, Vec<u8>);

#[derive(Clone, Default)]
struct Db(Arc<Mutex<Vec<Row>>>);

impl Db {
    fn rows(&self) -> MutexGuard<'_, Vec<Row>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn keys(&self) -> Vec<(u32, u64, u32)> {
        self.rows().iter().map(|r| (r.0, r.2, r.3)).collect()
    }
}

impl FileDb for Db {
    fn delete_by_entity(&mut self, ent: u64) {
        self.rows().retain(|r| r.2 != ent);
    }

    fn delete(&mut self, crc: u32, kind: u8, ent: u64) {
        self.rows().retain(|r| (r.0, r.1, r.2) != (crc, kind, ent));
    }

    fn delete_exact(&mut self, crc: u32, kind: u8, ent: u64, part: u32) {
        self.rows().retain(|r| (r.0, r.1, r.2, r.3) != (crc, kind, ent, part));
    }

    fn delete_part(&mut self, ent: u64, part: u32) {
        self.rows().retain(|r| (r.2, r.3) != (ent, part));
    }

    fn reassign(&mut self, from: u64, to: u64) {
        self.rows().iter_mut().filter(|r| r.2 == from).for_each(|r| r.2 = to);
    }

    fn insert_or_replace(&mut self, crc: u32, data: &[u8], ent: u64, kind: Kind, part: u32) {
        let mut rows = self.rows();
        rows.retain(|r| r.0 != crc);
        rows.push((crc, kind as u8, ent, part, data.to_vec()));
    }

    fn select(&mut self, crc: u32, kind: u8, ent: u64, part: u32) -> Option<Vec<u8>> {
        self.rows().iter().find(|r| (r.0, r.1, r.2, r.3) == (crc, kind, ent, part)).map(|r| r.4.clone())
    }
}

fn storage() -> (Db, FileStorage) {
    let db = Db::default();
    (db.clone(), FileStorage { db: Some(Box::new(db)), cache: Vec::new() })
}

fn cached(fs: &FileStorage) -> Vec<(u32, u64)> {
    fs.cache.iter().map(|c| (c.crc, c.ent)).collect()
}

#[test]
fn store_returns_crc_and_replaces_its_row_and_cache_entry() {
    let (db, mut fs) = storage();
    let b = store(&mut fs, b"y", Kind::Png, 1, 0);
    let a = store(&mut fs, b"x", Kind::Png, 7, 2);
    assert_eq!(a, crc(b"x", Kind::Png));
    assert_eq!(db.keys(), [(b, 1, 0), (a, 7, 2)]);
    assert_eq!(store(&mut fs, b"x", Kind::Png, 8, 0), a);
    assert_eq!(cached(&fs), [(a, 8), (b, 1)]);
    assert_eq!(db.keys(), [(b, 1, 0), (a, 8, 0)]);
}

#[test]
fn a_cached_file_answers_any_entity_but_a_row_only_its_own_keys() {
    let (_, mut fs) = storage();
    let a = store(&mut fs, b"x", Kind::Jpg, 7, 3);
    assert_eq!(get(&mut fs, a, 0, 99, 0).as_deref(), Some(&b"x"[..]));
    fs.cache.clear();
    assert_eq!(get(&mut fs, a, 0, 7, 3), None, "type");
    assert_eq!(get(&mut fs, a, 1, 8, 3), None, "entity");
    assert_eq!(get(&mut fs, a, 1, 7, 0), None, "part");
    assert_eq!(get(&mut fs, a, 1, 7, 3).as_deref(), Some(&b"x"[..]));
    assert_eq!(cached(&fs), [(a, 7)]);
    assert_eq!(fs.cache[0].part, 0);
}

#[test]
fn a_full_cache_drops_the_least_recently_used() {
    let mut fs = FileStorage::default();
    let crcs: Vec<u32> = (0..1000u32).map(|i| store(&mut fs, &i.to_le_bytes(), Kind::Png, 1, 0)).collect();
    assert!(get(&mut fs, crcs[0], 0, 1, 0).is_some());
    store(&mut fs, b"one more", Kind::Png, 1, 0);
    assert_eq!(fs.cache.len(), 1000);
    assert!(get(&mut fs, crcs[0], 0, 1, 0).is_some());
    assert!(get(&mut fs, crcs[1], 0, 1, 0).is_none());
}

#[test]
fn removals_drop_the_cache_and_the_rows() {
    let (db, mut fs) = storage();
    let a = store(&mut fs, b"a", Kind::Png, 7, 0);
    let b = store(&mut fs, b"b", Kind::Png, 8, 0);
    let c = store(&mut fs, b"c", Kind::Png, 7, 1);
    remove(&mut fs, c, Kind::Png, 7);
    assert_eq!(db.keys(), [(a, 7, 0), (b, 8, 0)]);
    let d = store(&mut fs, b"d", Kind::Png, 9, 1);
    let e = store(&mut fs, b"e", Kind::Png, 9, 2);
    remove_exact(&mut fs, e, Kind::Png, 9, 1);
    assert_eq!(db.keys().last(), Some(&(e, 9, 2)), "another part's row stays");
    assert_eq!(cached(&fs), [(d, 9), (b, 8), (a, 7)], "its cache entry goes");
    remove_entity_num(&mut fs, 9, 1);
    remove_entity_num(&mut fs, 9, 2);
    remove_all_by_entity(&mut fs, 7);
    assert_eq!((db.keys(), cached(&fs)), (vec![(b, 8, 0)], vec![(b, 8)]));
}
