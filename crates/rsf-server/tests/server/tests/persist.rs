//! Persistence on the building fixture: a base (foundation, doorway, door, cupboard with an
//! auth list, recent members and upkeep wood, decay clocks) and the builder's inventory survive
//! save → restart with the same ids and state; a second save of the restored world is the
//! first's, byte for byte; the builder comes back into its sleeper.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physics::v3 as pv3;

use super::building::{aim_socket, builder, foundation, id_of, pose};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::Harness;
use super::privilege::{ME, cupboard, rpc};
use crate::building::{Block, Decay};
use crate::combat::hurt::Combat;
use crate::entity::inventory::{PlayerInventory, create_item};
use crate::entity::player::{Player, flags};
use crate::entity::{NetId, NetIndex, Transform};
use crate::loot::LootInventory;
use crate::persist::compare::compare;
use crate::persist::write::{records, to_bytes};
use crate::privilege::rpc::{ADD_AUTHORIZE, REMOVE_SELF_AUTHORIZE};
use crate::privilege::{DecayState, Privilege};
use crate::stability::Stability;

/// The world written and started again from its bytes (`+rsf.persist` on a restart), with no
/// downtime: the new wall clock starts where the old sim time ended.
pub fn restart(world: &World, content: crate::sim::Content) -> Harness {
    restart_with(world, content, |_| {})
}

pub fn restart_with(world: &World, content: crate::sim::Content, cfg: impl FnOnce(&mut crate::config::ServerConfig)) -> Harness {
    let (bytes, _) = to_bytes(world);
    let mut c = content;
    c.save = Some(crate::world::sav::from_bytes(&bytes).unwrap());
    let mut h = Harness::with_content(cfg, c);
    let t = f64::from(world.resource::<crate::sim::SimTime>().seconds());
    let epoch0 = world.resource::<crate::persist::Persist>().epoch0 + t;
    h.sim.world_mut().resource_mut::<crate::persist::Persist>().epoch0 = epoch0;
    h
}

fn at(w: &World, id: u64) -> Entity {
    w.resource::<NetIndex>().0[&NetId(id)]
}

/// What a base entity carries that must survive, as text.
fn state(w: &World, id: u64) -> String {
    let e = at(w, id);
    let items = |c: &crate::item::ItemContainer| -> Vec<(u64, i32, i32, i32)> {
        c.items.iter().map(|i| (i.uid, i.itemid, i.amount, i.position)).collect()
    };
    format!(
        "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        w.get::<Transform>(e).map(|t| t.position),
        w.get::<Block>(e),
        w.get::<Decay>(e).map(|d| d.building_id),
        w.get::<Combat>(e).map(|c| c.health),
        w.get::<Stability>(e).map(|s| (s.cached_stability, s.cached_distance_from_ground)),
        w.get::<Privilege>(e).map(|p| (p.authorized.iter().collect::<Vec<_>>(), p.recent.clone())),
        w.get::<LootInventory>(e).map(|c| items(&c.0)),
        w.get::<DecayState>(e).map(|s| (s.decay_timer, s.upkeep_timer)),
    )
}

/// A base on the fixture, its ids (foundation, doorway, door, cupboard).
fn base() -> (Builder, [u64; 4]) {
    let mut b = builder(1.5, 0.0, &[]);
    b.give_main("wood", 300);
    let f = foundation(&mut b);
    // Before the door: the door's leaf collider blocks the cupboard's line of sight from outside.
    let (tc, _) = cupboard(&mut b, &f);
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let m = aim_socket(&b, DOORWAY, id_of(&f), "foundation/sockets/wall-female/1", fp, fq, pv3(0.0, 0.0, -1.5));
    let dw = snapshot(&b.place(held, &m), DOORWAY).expect("doorway");
    let (dp, dq) = pose(&dw);
    let held = b.hold("door.hinged.wood");
    let m = aim_socket(&b, DOOR, id_of(&dw), "wall.doorway/sockets/doorway-female/1", dp, dq, pv3(0.0, 1.0, 0.0));
    let door = snapshot(&b.place(held, &m), DOOR).expect("door");
    rpc(&mut b, tc, ADD_AUTHORIZE, 42u64.to_le_bytes().to_vec());
    rpc(&mut b, tc, REMOVE_SELF_AUTHORIZE, Vec::new());
    let w = b.h.sim.world_mut();
    let mut wood = create_item(w, "wood").unwrap();
    wood.amount = 120;
    let tce = at(w, tc);
    w.get_mut::<LootInventory>(tce).unwrap().0.insert(wood).unwrap();
    // The restarted sim reads the wall clock while it loads, before `restart` moves it on: a
    // member counted during this fast-forwarded test would be in its future and pruned.
    for (_, t) in &mut w.get_mut::<Privilege>(tce).unwrap().recent {
        *t -= 100;
    }
    let fe = at(w, id_of(&f));
    if let Some(mut s) = w.get_mut::<DecayState>(fe) {
        s.decay_timer = 12.5;
        s.upkeep_timer = -300.0;
    }
    // As past the rotate/demolish windows: a load closes them anyway (BuildingBlock.Load).
    let mut q = w.query::<&mut crate::building::Placed>();
    for mut p in q.iter_mut(w) {
        p.flags &= !(crate::building::block::flags::DEMOLISH | crate::building::block::flags::CAN_ROTATE);
        p.stop_demolishable_at = None;
        p.stop_rotatable_at = None;
    }
    b.h.advance(Duration::from_millis(200));
    (b, [id_of(&f), id_of(&dw), id_of(&door), tc])
}

fn player_state(w: &World, e: Entity) -> String {
    let inv = w.get::<PlayerInventory>(e).unwrap();
    let items: Vec<String> = inv
        .containers
        .0
        .iter()
        .flat_map(|c| &c.items)
        .map(|i| format!("{} {} {} {} {}", i.uid, i.itemid, i.amount, i.position, i.held_entity))
        .collect();
    let p = w.get::<Player>(e).unwrap();
    format!("{items:?} {} {} {:?}", p.userid, p.health, w.get::<Transform>(e).map(|t| t.position))
}

#[test]
fn a_dropped_item_keeps_its_item_and_resting_place() {
    let mut h = Harness::new();
    let w = h.sim.world_mut();
    let mut wood = create_item(w, "wood").unwrap();
    wood.amount = 77;
    let uid = wood.uid;
    let e = crate::entity::world_item::drop(w, wood, crate::math::Vec3::new(3.0, 30.0, 4.0)).unwrap();
    let id = w.get::<crate::entity::Networkable>(e).unwrap().id.0;
    for _ in 0..80 {
        h.advance(Duration::from_millis(100));
    }
    let w = h.sim.world();
    let rest = w.get::<Transform>(at(w, id)).unwrap().position;
    let content = crate::sim::Content {
        truth: crate::testing::synthetic_truth(),
        ..Default::default()
    };
    let h2 = restart(w, content);
    let w2 = h2.sim.world();
    let e2 = at(w2, id);
    let item = &w2.get::<crate::entity::world_item::WorldItem>(e2).unwrap().0;
    assert_eq!((item.uid, item.amount), (uid, 77));
    let p = w2.get::<Transform>(e2).unwrap().position;
    assert!((p.y - rest.y).abs() < 0.05, "{p:?} vs {rest:?}");
}

/// A save file of its own, gone with its backups on drop.
struct SaveFile(std::path::PathBuf);

impl SaveFile {
    fn new(w: &mut World, name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("rsf-{name}-{}.sav", std::process::id()));
        w.resource_mut::<crate::persist::Persist>().path = Some(path.clone());
        Self(path)
    }

    /// The first item's amount in cupboard `tc`, set unannounced, saved by `save` and read from the file.
    fn amount_after(&self, w: &mut World, tc: u64, amount: i32, save: impl FnOnce(&mut World)) -> i32 {
        w.get_mut::<LootInventory>(at(w, tc)).unwrap().0.items[0].amount = amount;
        save(w);
        let sav = crate::world::sav::load(&self.0).unwrap();
        let rec = sav.entities.iter().find(|e| e.base_networkable.as_ref().is_some_and(|n| n.uid.0 == tc)).unwrap();
        rec.storage_box.as_ref().unwrap().contents.as_ref().unwrap().contents[0].amount
    }
}

impl Drop for SaveFile {
    fn drop(&mut self) {
        for f in [self.0.clone(), self.0.with_extension("sav.1"), self.0.with_extension("sav.2")] {
            _ = std::fs::remove_file(f);
        }
    }
}

/// A live server's autosave holds a change no `InvalidateNetworkCache` announced.
#[test]
fn a_live_autosave_writes_an_unannounced_change() {
    let (mut b, [.., tc]) = base();
    let w = b.h.sim.world_mut();
    let file = SaveFile::new(w, "live-autosave");
    {
        let mut p = w.resource_mut::<crate::persist::Persist>();
        (p.interval, p.host_date, p.loaded) = (0.0, true, true);
    }
    assert!(crate::persist::boot_cache::is_live(w));
    crate::determinism::start::install_free(w);
    let autosave = |w: &mut World| {
        w.resource_mut::<crate::persist::Persist>().next_check = 0.0;
        crate::persist::save_regularly(w);
        while w.resource::<crate::persist::Persist>().waits > 0 {
            crate::persist::save_regularly(w);
        }
        w.resource::<crate::persist::Persist>().writer.wait();
    };
    let mut saved = |amount| file.amount_after(w, tc, amount, autosave);
    assert_eq!((saved(90), saved(80)), (90, 80));
}

/// `SaveRegularly` first looks a second after the start, and only its own saves restart its interval.
#[test]
fn the_autosave_waits_a_second_and_ignores_server_save() {
    let path = std::env::temp_dir().join(format!("rsf-regular-{}.sav", std::process::id()));
    let file = SaveFile(path.clone());
    let mut h = Harness::with(|c| (c.persist, c.save_interval) = (Some(path.clone()), 0));
    assert!(!path.exists(), "at the start");
    h.advance(Duration::from_secs(1));
    assert!(!path.exists(), "a second later the caches fill");
    h.advance(Duration::from_millis(30));
    assert!(path.exists(), "written a frame on");
    h.sim.world_mut().resource_mut::<crate::persist::Persist>().interval = 10.0;
    let passes = |h: &mut Harness, secs: u32| {
        std::fs::remove_file(&path).unwrap();
        for _ in 0..secs {
            h.advance(Duration::from_secs(1));
            h.advance(Duration::from_millis(30));
        }
        path.exists()
    };
    assert!(!passes(&mut h, 8));
    crate::console::run(h.sim.world_mut(), &crate::console::Source::Server, "server.save");
    assert!(passes(&mut h, 3), "11 s after its last save");
    drop(file);
}

/// ConVar.Server.save: every `saveList` entity's caches go before the save. An autosave with caches on keeps the
/// old bytes of an unannounced change; `server.save` writes it.
#[test]
fn server_save_drops_every_cache() {
    let (mut b, [.., tc]) = base();
    let w = b.h.sim.world_mut();
    let file = SaveFile::new(w, "server-save");
    crate::persist::boot_cache::start_empty(w);
    let autosave = |w: &mut World| _ = crate::persist::save_now(w);
    assert_eq!(file.amount_after(w, tc, 90, autosave), 90);
    assert_eq!(file.amount_after(w, tc, 80, autosave), 90, "the cache is stale");
    let command = |w: &mut World| _ = crate::console::run(w, &crate::console::Source::Server, "server.save");
    assert_eq!(file.amount_after(w, tc, 70, command), 70);
}

/// `recs` as a disk load saves them again: each rotation round-tripped (`entity::saved::loaded_euler`).
fn as_loaded(mut recs: Vec<rsf_proto::generated::protobuf::Entity>) -> Vec<rsf_proto::generated::protobuf::Entity> {
    for b in recs.iter_mut().filter_map(|e| e.base_entity.as_deref_mut()) {
        b.rot = crate::entity::saved::loaded_euler(crate::math::Vec3::from_proto(&b.rot)).proto();
    }
    recs
}

#[test]
fn a_base_and_its_builder_survive_a_restart_and_resave_byte_exact() {
    let (b, ids) = base();
    let w1 = b.h.sim.world();
    let me = b.player();
    let me_id = w1.get::<crate::entity::Networkable>(me).unwrap().id.0;
    let before: Vec<String> = ids.iter().map(|&id| state(w1, id)).collect();
    let me_before = player_state(w1, me);
    let mut h2 = restart(w1, content(&[]));
    let w2 = h2.sim.world();
    for (i, &id) in ids.iter().enumerate() {
        assert_eq!(state(w2, id), before[i], "entity {id}");
    }
    let sleeper = at(w2, me_id);
    assert_eq!(player_state(w2, sleeper), me_before);
    let p = w2.get::<Player>(sleeper).unwrap();
    assert!(p.has(flags::SLEEPING) && !p.has(flags::CONNECTED) && p.owner.is_none());
    // Everything but the builder (connected then, a sleeper now) saves as it did.
    let type_of = |p: u32| p.to_string();
    records(w2); // a process's first save takes unpooled PlayerNameIDs, see entity::msg_pool; w1 saved in `restart`
    let r = compare(&as_loaded(records(w1)), &records(w2), type_of);
    let others: Vec<_> = r.differ.iter().filter(|(u, _, _)| *u != me_id).collect();
    assert!(others.is_empty(), "{}", r.summary());
    assert!(r.only_a.is_empty() && r.only_b.is_empty() && r.same_order, "{}", r.summary());
    // The restored world saves as it loaded, each load round-tripping rotations once more.
    let h3 = restart(w2, content(&[]));
    records(h3.sim.world());
    let r = compare(&as_loaded(records(w2)), &records(h3.sim.world()), type_of);
    assert!(r.differ.is_empty() && r.only_a.is_empty() && r.only_b.is_empty() && r.same_order, "{}", r.summary());
    // The builder's next join resumes the sleeper: same id, same inventory.
    h2.join(1, ME);
    let w2 = h2.sim.world();
    let e = w2.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
    assert_eq!(e, sleeper);
    assert_eq!(w2.get::<Player>(e).unwrap().owner, Some(crate::net::ConnId(1)));
    assert_eq!(player_state(w2, e), me_before);
}
