//! A live autosave's disk part runs beside the tick (`persist::background`): never two at once, waited for by
//! `server.save` and shutdown, the old file kept when the disk fails.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use bevy_ecs::prelude::*;

use super::harness::Harness;
use crate::persist::{Persist, save_regularly};

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("rsf-background-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn world(&self) -> PathBuf {
        self.0.join("w.sav")
    }

    /// Entities in the save, its `.1` too; a torn file fails.
    fn saved(&self) -> [usize; 2] {
        [self.world(), self.0.join("w.sav.1")].map(|p| crate::world::sav::load(&p).unwrap().entities.len())
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A live server (`host_date`), a frame old, whose autosave is always due.
fn server(path: &Path) -> Harness {
    let mut h = Harness::with(|c| (c.persist, c.save_interval) = (Some(path.to_owned()), 0));
    h.sim.world_mut().resource_mut::<Persist>().host_date = true;
    h.advance(Duration::from_millis(30));
    assert!(crate::persist::boot_cache::is_live(h.sim.world()));
    h
}

/// The writer held by a job that ends when the sender goes.
fn hold(w: &World) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    w.resource::<Persist>().writer.start(move || _ = rx.recv());
    tx
}

fn autosave(w: &mut World) {
    w.resource_mut::<Persist>().next_check = 0.0;
    save_regularly(w);
    finish(w);
}

fn finish(w: &mut World) {
    while w.resource::<Persist>().waits > 0 {
        save_regularly(w);
    }
}

fn wait(w: &World) {
    w.resource::<Persist>().writer.wait();
}

#[test]
fn an_autosave_waits_while_one_is_being_written() {
    let dir = Dir::new("busy");
    let mut h = server(&dir.world());
    let held = hold(h.sim.world());
    autosave(h.sim.world_mut());
    assert_eq!(h.sim.world().resource::<Persist>().waits, 0, "none began");
    assert!(!dir.world().exists());
    drop(held);
    wait(h.sim.world());
    autosave(h.sim.world_mut());
    wait(h.sim.world());
    autosave(h.sim.world_mut());
    wait(h.sim.world());
    let [now, before] = dir.saved();
    assert_eq!(now, before, "two in a row, both whole");
}

/// Caches built a frame apart, then vanilla's `WriteEntities`: one killed since is out, one that sent an update is
/// built again, a new one is in, one changed without an update is as its cache was.
#[test]
fn what_changes_while_the_caches_fill() {
    let dir = Dir::new("warm");
    let mut h = server(&dir.world());
    let w = h.sim.world_mut();
    let drop = |w: &mut World, amount: i32| {
        let mut wood = crate::entity::inventory::create_item(w, "wood").unwrap();
        wood.amount = amount;
        crate::entity::world_item::drop(w, wood, crate::math::Vec3::new(3.0, 30.0, 4.0 + amount as f32)).unwrap()
    };
    let [killed, updated, silent] = [1, 2, 3].map(|n| drop(w, n));
    w.resource_mut::<Persist>().frame_budget = 0.0;
    w.resource_mut::<Persist>().next_check = 0.0;
    save_regularly(w);
    assert!(w.resource::<Persist>().warming.left() > 0, "one entity a frame");
    while w.resource::<Persist>().warming.left() > 0 {
        save_regularly(w);
    }
    assert!(!dir.world().exists());
    crate::entity::kill::kill(w, killed);
    for (e, amount) in [(updated, 20), (silent, 30)] {
        w.get_mut::<crate::entity::world_item::WorldItem>(e).unwrap().0.amount = amount;
    }
    crate::entity::net_cache::invalidate(w, updated);
    drop(w, 4);
    finish(w);
    wait(w);
    let sav = crate::world::sav::load(&dir.world()).unwrap();
    let mut amounts: Vec<i32> = sav.entities.iter().filter_map(|e| Some(e.world_item.as_ref()?.item.as_ref()?.amount)).collect();
    amounts.sort_unstable();
    assert_eq!(amounts, [3, 4, 20]);
    autosave(w);
    wait(w);
    let sav = crate::world::sav::load(&dir.world()).unwrap();
    assert!(sav.entities.iter().any(|e| e.world_item.as_ref().and_then(|i| i.item.as_ref()).is_some_and(|i| i.amount == 30)), "no cache outlives its save");
}

#[test]
fn server_save_waits_for_the_running_one() {
    let dir = Dir::new("command");
    let mut h = server(&dir.world());
    let held = hold(h.sim.world());
    let late = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(held);
    });
    let writer = h.sim.world().resource::<Persist>().writer.clone();
    crate::console::run(h.sim.world_mut(), &crate::console::Source::Server, "server.save");
    assert!(!writer.busy() && dir.world().exists());
    assert!(late.is_finished() || late.join().is_ok());
}

#[test]
fn shutdown_right_after_an_autosave_leaves_both_saves_whole() {
    let dir = Dir::new("shutdown");
    let mut h = server(&dir.world());
    autosave(h.sim.world_mut());
    h.sim.shutdown(Duration::from_secs(2), Vec::new());
    assert!(!h.sim.world().resource::<Persist>().writer.busy());
    let [now, before] = dir.saved();
    assert_eq!(now, before);
    assert!(!dir.0.join("w.sav.new").exists());
}

#[test]
fn a_failing_disk_keeps_the_old_save() {
    let dir = Dir::new("disk");
    let mut h = server(&dir.world());
    std::fs::write(dir.world(), b"old").unwrap();
    // a directory in the way of the temp file
    std::fs::create_dir(dir.0.join("w.sav.new")).unwrap();
    autosave(h.sim.world_mut());
    wait(h.sim.world());
    assert_eq!(std::fs::read(dir.world()).unwrap(), b"old");
    std::fs::remove_dir(dir.0.join("w.sav.new")).unwrap();
    autosave(h.sim.world_mut());
    wait(h.sim.world());
    assert!(crate::world::sav::load(&dir.world()).is_ok(), "the next one works again");
}
