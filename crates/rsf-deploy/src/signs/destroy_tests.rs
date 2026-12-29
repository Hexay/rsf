use super::*;
use crate::file_storage::Cached;
use crate::signs::{Class, Frame, Sign};

fn file(crc: u32, ent: u64) -> Cached {
    Cached { crc, ent, part: 0, data: std::sync::Arc::from(&[0u8][..]) }
}

#[derive(Default)]
struct T {
    easels: Vec<u64>,
    dead: Vec<u64>,
    log: Vec<String>,
    fs: FileStorage,
    loading: bool,
    no_net: bool,
}

impl Env for T {
    fn can_build(&mut self, _: u64) -> bool {
        false
    }
    fn queue_sync_var(&mut self, id: u8) {
        self.log.push(format!("queue {id}"));
    }
}

impl SignEnv for T {
    fn find_easel(&mut self, id: u64) -> Option<u64> {
        self.log.push(format!("find {id}"));
        self.easels.contains(&id).then_some(id)
    }
    fn is_alive(&mut self, ent: u64) -> bool {
        !self.dead.contains(&ent)
    }
    fn remove_painting(&mut self, easel: u64, sign: u64) {
        self.log.push(format!("remove {easel} {sign}"));
    }
    fn base_do_server_destroy(&mut self, ent: u64) {
        self.log.push(format!("base destroy {ent}"));
    }
    fn base_server_init(&mut self, ent: u64) {
        self.log.push(format!("base init {ent}"));
    }
    fn has_net(&mut self, _: u64) -> bool {
        !self.no_net
    }
    fn file_storage(&mut self) -> &mut FileStorage {
        &mut self.fs
    }
    fn is_loading_save(&mut self) -> bool {
        self.loading
    }
    fn spawn_io_ent(&mut self, frame: u64) {
        self.log.push(format!("spawn {frame}"));
    }
}

#[test]
fn parent_easel_caches_until_the_easel_dies() {
    let mut env = T { easels: vec![5, 6], ..T::default() };
    let mut s = Sign::new(1, Class::Signage, 1, false);
    assert_eq!(parent_easel(&mut env, &mut s), None);
    s.easel_id = 5;
    assert_eq!(parent_easel(&mut env, &mut s), Some(5));
    s.easel_id = 6;
    assert_eq!(parent_easel(&mut env, &mut s), Some(5), "the stale cache sticks");
    env.dead.push(5);
    assert_eq!(parent_easel(&mut env, &mut s), Some(6));
    assert_eq!(env.log, ["find 5", "find 6"]);
}

#[test]
fn signage_destroy_leaves_the_easel_then_clears_files_and_slots() {
    let mut env = T { easels: vec![5], ..T::default() };
    env.fs.cache = vec![file(10, 1), file(11, 2)];
    let mut s = Sign::new(1, Class::Signage, 2, false);
    s.easel_id = 5;
    s.texture_ids = Some(vec![3, 4]);
    do_server_destroy(&mut env, &mut s);
    assert_eq!(env.log, ["base destroy 1", "find 5", "remove 5 1", "queue 0"]);
    assert_eq!(s.easel_id, 0);
    assert_eq!(s.texture_ids, Some(vec![0, 0]));
    assert_eq!(env.fs.cache, vec![file(11, 2)]);
}

#[test]
fn frame_and_pumpkin_destroy() {
    let mut env = T { no_net: true, ..T::default() };
    env.fs.cache = vec![file(10, 1)];
    let mut f = Sign::new(1, Class::PhotoFrame, 0, false);
    f.overlay_crc = 9;
    do_server_destroy(&mut env, &mut f);
    assert_eq!(f.overlay_crc, 0);
    assert_eq!(env.fs.cache, vec![file(10, 1)], "no net: files stay");
    assert_eq!(env.log, ["base destroy 1"], "EaselId already 0: no sync var");
    let mut env = T::default();
    let mut p = Sign::new(2, Class::CarvablePumpkin, 1, false);
    p.easel_id = 7;
    do_server_destroy(&mut env, &mut p);
    assert_eq!(env.log, ["base destroy 2"]);
    assert_eq!(p.easel_id, 7);
}

#[test]
fn io_frames_spawn_their_child_only_fresh() {
    let mut env = T::default();
    let mut s = Sign::new(1, Class::PhotoFrame, 0, false);
    s.frame = Frame::Shutter;
    frame_server_init(&mut env, &s);
    env.loading = true;
    s.frame = Frame::Plain;
    s.has_toggle = true;
    frame_server_init(&mut env, &s);
    s.has_toggle = false;
    frame_server_init(&mut env, &s);
    assert_eq!(env.log, ["base init 1", "spawn 1", "base init 1"]);
}
