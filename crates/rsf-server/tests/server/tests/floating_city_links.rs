//! What the entities nested in a floating city know of each other: its lifts answer their buttons, its card tables and slot
//! machines own their storages, on a fresh city and after a restart.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Payload, RpcMessage};

use super::damage_fixture::player;
use super::harness::{A_ID, Harness};
use super::persist_aboard::{Record, saved, uid};
use super::seats_saved::{boot, spawn};
use crate::children::ChildTemplates;
use crate::deployable::ctx;
use crate::entity::Networkable;
use crate::math::Vec3;
use crate::truth::Prefabs;
use crate::world::sav::SavFile;

fn city(i: usize) -> String {
    format!("assets/bundled/prefabs/deepsea/deepsea_floatingcity{i}.prefab")
}

/// (field, the prefab it names) of every reference `r` holds.
fn refs(r: &Record) -> Vec<(&'static str, u64)> {
    let mut out = Vec::new();
    if let Some(io) = r.io_entity.as_deref() {
        out.extend(io.inputs.iter().map(|c| ("input", c.connected_id.0)));
        out.extend(io.outputs.iter().map(|c| ("output", c.connected_id.0)));
    }
    if let Some(e) = r.elevator.as_deref() {
        out.push(("spawnedLift", e.spawned_lift.0));
        out.extend(e.floor_list.iter().map(|f| ("floor", f.0)));
    }
    out.extend(r.elevator_lift.as_deref().map(|l| ("owner", l.owner.0)));
    out.extend(r.simple_uid.as_deref().map(|s| ("table", s.uid.0)));
    out.extend(r.slot_machine.as_deref().map(|s| ("stake", s.storage_id.0)));
    out.retain(|r| r.1 != 0);
    out
}

/// The references of `records`, each as (own prefab, field, prefab it names); 0 where nobody has the id.
fn named<'r>(records: impl Iterator<Item = &'r Record> + Clone) -> Vec<(u32, &'static str, u32)> {
    let prefab = |id: u64| records.clone().find(|r| uid(r) == id).and_then(|r| r.base_networkable.as_deref()).map_or(0, |n| n.prefab_id);
    let mut out: Vec<_> = records.clone().flat_map(|r| refs(r).into_iter().map(move |(f, id)| (uid(r), f, id))).map(|(u, f, id)| (prefab(u), f, prefab(id))).collect();
    out.sort_unstable();
    out
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_citys_entities_name_each_other() {
    let mut sim = boot(None);
    let w = sim.world_mut();
    // within the map's bounds: a lift beyond them is killed
    let ids: Vec<u64> = (1u16..=4).map(|i| spawn(w, &city(i.into()), f32::from(i) * 300.0 - 750.0)).collect();
    sim.step(Duration::from_millis(50), Vec::new());
    let fresh = saved(sim.world());
    let mut again = boot(Some(saved(sim.world())));
    // ElevatorStatic.PostServerLoad finds its floors a second later
    for ms in [50, 1200, 1250] {
        again.step(Duration::from_millis(ms), Vec::new());
    }
    let loaded = saved(again.world());
    let w = sim.world();
    for (i, &id) in ids.iter().enumerate() {
        let defs = w.resource::<ChildTemplates>().get(w.resource::<Prefabs>().id_of(&city(i + 1)).unwrap()).unwrap();
        let wanted = named(defs.iter().map(|d| &d.disk));
        assert!(wanted.len() > 20, "city {}: {}", i + 1, wanted.len());
        let next = ids.get(i + 1).copied().unwrap_or(u64::MAX);
        for (sav, when) in [(&fresh, "fresh"), (&loaded, "restarted")] {
            let got = named(sav.entities.iter().filter(|r| (id..next).contains(&uid(r))));
            assert_eq!(got, wanted, "city {} {when}", i + 1);
        }
    }
}

fn of_type(h: &mut Harness, from: u64, t: &str) -> Vec<Entity> {
    let w = h.sim.world_mut();
    let mut v: Vec<(u64, Entity)> = w.query::<(Entity, &Networkable)>().iter(w).filter(|(_, n)| n.id.0 > from).map(|(e, n)| (n.id.0, e)).collect();
    v.sort_unstable();
    v.into_iter().map(|(_, e)| e).filter(|&e| ctx::is(h.sim.world(), e, t)).collect()
}

/// A player at the lower floor presses its button: the lift comes down from the top.
fn lift_answers(sav: Option<SavFile>, id: Option<u64>) {
    let mut sim = boot(sav);
    let id = id.unwrap_or_else(|| spawn(sim.world_mut(), &city(1), 0.0));
    let mut h = Harness::from_sim(sim);
    let button = of_type(&mut h, id, "PressButton")[0];
    let lift = of_type(&mut h, id, "ElevatorLift")[0];
    let w = h.sim.world();
    let y = |w: &World| crate::entity::bounds::position(w, lift).unwrap().y;
    let top = y(w);
    let at = crate::entity::bounds::position(w, button).unwrap();
    let front = crate::building::geom::rot(crate::entity::bounds::rotation_of(w, button), rsf_physics::v3(0.0, 0.0, 1.0));
    let spot = Vec3::new(at.x + front.x, at.y - 1.1, at.z + front.z);
    h.join(1, A_ID);
    let me = player(&h, 1);
    h.wake(1, spot);
    let w = h.sim.world_mut();
    crate::entity::antihack::teleport(w, me, spot);
    let name_id = w.resource::<crate::truth::StringPool>().get("RPC_Press");
    let entity = w.get::<Networkable>(button).unwrap().id.0;
    h.advance(Duration::from_millis(1500));
    h.send(1, RpcMessage { entity, name_id, args: Vec::new() }.encode().unwrap());
    h.advance(Duration::from_millis(100));
    let w = h.sim.world();
    let stands = crate::entity::bounds::position(w, me);
    assert!(crate::base::flags::has(w, button, crate::base::flags::ON), "not pressed: button {at:?}, front {front:?}, player {stands:?}");
    // LeanTween's step is capped: frame by frame
    for _ in 0..200 {
        h.advance(Duration::from_millis(100));
    }
    let w = h.sim.world();
    assert!((top - 9.0 - y(w)).abs() < 0.01, "the lift was at {top}, now {}", y(w));
    // ElevatorLiftStatic.NotifyNewFloor: up, not down
    assert!(crate::base::flags::has(w, lift, crate::base::flags::RESERVED3));
    assert!(!crate::base::flags::has(w, lift, crate::base::flags::RESERVED4));
}

/// `BoatBuildingStation.ServerInit`'s FinishBuilding starts a cooldown of 5 s, and then anybody can build there.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn an_islands_boat_station_is_free_after_its_cooldown() {
    use crate::base::flags::{BUSY, ON, has};
    let mut sim = boot(None);
    // at sea level, where the island's own things stand in the station's build area
    for i in 1u8..=4 {
        let w = sim.world_mut();
        let path = format!("assets/bundled/prefabs/deepsea/islands/deepsea_island_tropical{i}.prefab");
        let prefab = w.resource::<Prefabs>().id_of(&path).unwrap();
        crate::entity::spawn::create_entity(w, prefab, Vec3::new(1200.0, 0.0, f32::from(i) * 400.0), Vec3::ZERO).unwrap();
    }
    let mut h = Harness::from_sim(sim);
    let stations = of_type(&mut h, 0, "BoatBuildingStation");
    assert!(stations.len() >= 4, "{}", stations.len());
    let flags = |h: &Harness, f| stations.iter().filter(|&&s| has(h.sim.world(), s, f)).count();
    assert_eq!((flags(&h, BUSY), flags(&h, ON)), (stations.len(), 0));
    h.advance(Duration::from_millis(5500));
    assert_eq!((flags(&h, BUSY), flags(&h, ON)), (0, 0));
}

/// Vanilla's save of a city at sea level has a planter at y 0x409fae14: the prefab's own 4.99.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_citys_entities_stand_where_the_prefab_has_them() {
    let mut sim = boot(None);
    let w = sim.world_mut();
    let prefab = w.resource::<Prefabs>().id_of(&city(4)).unwrap();
    crate::entity::spawn::create_entity(w, prefab, Vec3::ZERO, Vec3::ZERO).unwrap();
    let planter = w.resource::<ChildTemplates>().get(prefab).unwrap().iter().map(|d| d.prefab).find(|&p| w.resource::<Prefabs>().get(p).unwrap().path.ends_with("planter.small.respawning.static.prefab")).unwrap();
    let ys: Vec<u32> = w.query::<(&Networkable, &crate::entity::Transform)>().iter(w).filter(|(n, _)| n.prefab_id == planter).map(|(_, t)| t.position.y.to_bits()).collect();
    assert!(ys.contains(&0x409f_ae14), "{ys:x?}");
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_citys_lift_comes_when_called() {
    lift_answers(None, None);
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_citys_lift_comes_after_a_restart() {
    let mut sim = boot(None);
    let id = spawn(sim.world_mut(), &city(1), 0.0);
    sim.step(Duration::from_millis(50), Vec::new());
    let sav = saved(sim.world());
    lift_answers(Some(sav), Some(id));
}
