//! Painted and locked signs after a restart, with and without the files db they were painted into.

use std::path::PathBuf;

use bevy_ecs::prelude::{Entity, World};
use rsf_deploy::file_storage::{Kind, crc};

use super::building_harness::Builder;
use super::harness::Harness;
use super::persist::restart_with;
use super::pumpkin_paint::{PNG, drawing_of};
use super::signs_carried::{SIGN, SIGN_ITEM, at_spawn, place, send, sign_content};
use crate::base::flags::LOCKED;
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetIndex, Networkable, file_storage};
use crate::net::ConnId;

const CLASSES: [&str; 2] = ["Signage", "CarvablePumpkin"];

struct Server {
    dir: PathBuf,
    class: &'static str,
    painted: bool,
}

impl Server {
    /// One locked sign, painted or blank, on a server of its own.
    fn new(class: &'static str, test: &str, painted: bool) -> (Self, Builder) {
        let dir = std::env::temp_dir().join(format!("rsf-signs-{test}-{class}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("cfg")).unwrap();
        let s = Self { dir, class, painted };
        let mut b = Builder::new(Harness::with_content(|c| s.config(c), sign_content(class)));
        let held = b.hold(SIGN_ITEM);
        let (sign, _) = place(&mut b, held);
        if painted {
            send(&mut b, sign, &format!("{class}.UpdateSign"), drawing_of(0, PNG));
        }
        send(&mut b, sign, &format!("{class}.LockSign"), vec![]);
        assert_eq!(s.sign(&b.h), (s.picture(), true));
        (s, b)
    }

    fn config(&self, c: &mut crate::config::ServerConfig) {
        at_spawn(c);
        c.cfg_dir = Some(self.dir.join("cfg"));
        c.blueprints.db = Some(None);
        c.clans.db = Some(None);
        c.player_states = Some(None);
    }

    fn db(&self) -> PathBuf {
        self.dir.join("sv.files.289.db")
    }

    fn picture(&self) -> Vec<u32> {
        vec![if self.painted { crc(PNG, Kind::Png) } else { 0 }]
    }

    fn restart(&self, w: &World) -> Harness {
        restart_with(w, sign_content(self.class), |c| self.config(c))
    }

    /// The sign's pictures as a client gets them, and its lock.
    fn sign(&self, h: &Harness) -> (Vec<u32>, bool) {
        let w = h.sim.world();
        let is_sign = |e: &&Entity| w.get::<Networkable>(**e).is_some_and(|n| n.prefab_id == SIGN);
        let e = *w.resource::<NetIndex>().0.values().find(is_sign).unwrap();
        let info = SaveInfo { for_connection: ConnId(1), time: 0.0, frame: 0, for_disk: false, real: None };
        (save(w, e, info).unwrap().sign.unwrap().image_ids, crate::deployable::ctx::has(w, e, LOCKED))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_sign_keeps_picture_and_lock_when_its_file_is_there() {
    for class in CLASSES {
        let (s, b) = Server::new(class, "kept", true);
        assert_eq!(s.sign(&s.restart(b.h.sim.world())), (s.picture(), true), "{class}");
    }
}

#[test]
fn a_picture_whose_file_is_gone_is_cleared_and_its_sign_unlocked() {
    for class in CLASSES {
        let (s, mut b) = Server::new(class, "gone", true);
        let e = b.spawned(SIGN)[0].1;
        file_storage::remove_all_by_entity(b.h.sim.world_mut(), e);
        assert_eq!(s.sign(&s.restart(b.h.sim.world())), (vec![0], false), "{class}");
    }
}

#[test]
fn a_blank_sign_is_unlocked_by_a_restart() {
    for class in CLASSES {
        let (s, b) = Server::new(class, "blank", false);
        assert_eq!(s.sign(&s.restart(b.h.sim.world())), (vec![0], false), "{class}");
    }
}

/// Not only at the first start, whose own db is there at the second.
#[test]
fn a_save_moved_without_its_files_loses_no_painting_and_no_lock() {
    for class in CLASSES {
        let (s, mut b) = Server::new(class, "moved", true);
        for start in 1..=3 {
            if start == 1 {
                std::fs::remove_file(s.db()).unwrap();
            }
            b.h = s.restart(b.h.sim.world());
            assert_eq!(s.sign(&b.h), (s.picture(), true), "{class}, start {start}");
            assert!(s.db().exists(), "{class}, start {start}");
        }
    }
}

/// The window's save of a running server: vanilla never loaded it, so it unlocked nothing.
#[test]
fn a_live_snapshot_is_left_as_it_is() {
    let (s, b) = Server::new("Signage", "live", false);
    let mut content = sign_content("Signage");
    content.pins.live_save = true;
    let h = restart_with(b.h.sim.world(), content, |c| s.config(c));
    assert_eq!(s.sign(&h), (vec![0], true));
}
