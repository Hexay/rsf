//! Seats whose prefab has saving off (a sofa's, a mess table's, a bike's) are saved with their vehicle and are there after a
//! restart, with the game's own prefabs.

use bevy_ecs::prelude::*;
use rsf_net::{Payload, RpcMessage};

use super::damage_fixture::player;
use super::harness::{A_ID, Harness};
use super::persist_aboard::{parent_uid, record, saved, uid};
use crate::children::{ChildTemplates, templates::Attach};
use crate::deployable::ctx;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::Vec3;
use crate::sim::Sim;
use crate::truth::Prefabs;
use crate::vehicle::seats_of;
use crate::world::sav::SavFile;

const SOFA: &str = "assets/bundled/prefabs/static/sofa.static.prefab";
const VEHICLES: [&str; 5] = [
    SOFA,
    "assets/bundled/prefabs/static/mess_hall_table.mountable.static.prefab",
    "assets/content/vehicles/bikes/pedalbike.prefab",
    "assets/content/vehicles/bikes/motorbike.prefab",
    "assets/content/vehicles/snowmobiles/snowmobile.prefab",
];
/// Above the map, clear of everything on it.
pub(super) const HEIGHT: f32 = 300.0;

pub(super) fn boot(save: Option<SavFile>) -> Sim {
    let out = std::path::Path::new(super::player_water::OUT);
    let mut c = crate::config::ServerConfig::new(out.join("m2-26139947/proceduralmap.1000.12345.289.map"));
    c.truth = std::env::var("RSF_STAGED_TRUTH").map_or_else(|_| out.join("truth/26139947"), Into::into);
    c.colliders = Some(out.join("physics/26139947/colliders5.bin"));
    c.physx = false;
    c.determ.start_follows = true;
    let (map, mut content, combat) = crate::runtime::load_world(&c).unwrap();
    content.save = save;
    let mut sim = Sim::new(c, map, Box::new(crate::conn::auth::DevAuth::default()), content);
    sim.world_mut().insert_resource(combat);
    crate::determinism::start::install_free(sim.world_mut());
    sim
}

pub(super) fn spawn(w: &mut World, path: &str, x: f32) -> u64 {
    let prefab = w.resource::<Prefabs>().id_of(path).unwrap();
    let e = crate::entity::spawn::create_entity(w, prefab, Vec3::new(x, HEIGHT, 0.0), Vec3::ZERO).unwrap();
    ctx::net_id(w, e)
}

pub(super) fn entity(w: &World, id: u64) -> Entity {
    w.resource::<NetIndex>().0[&NetId(id)]
}

/// The seats of each vehicle: how many its prefab has, net ids there are.
fn seats(w: &mut World, ids: &[u64]) -> Vec<Vec<u64>> {
    ids.iter().map(|&id| seats_of(w, entity(w, id)).into_iter().map(|s| ctx::net_id(w, s)).collect()).collect()
}

fn spawned() -> (Sim, Vec<u64>) {
    let mut sim = boot(None);
    let ids = (0u8..).zip(VEHICLES).map(|(i, p)| spawn(sim.world_mut(), p, f32::from(i) * 20.0)).collect();
    (sim, ids)
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_vehicles_seats_are_there_after_a_restart() {
    let (mut sim, ids) = spawned();
    let before = seats(sim.world_mut(), &ids);
    assert_eq!(before.iter().map(Vec::len).collect::<Vec<_>>(), [2, 4, 1, 1, 2]);
    let mut again = boot(Some(saved(sim.world())));
    assert_eq!(seats(again.world_mut(), &ids), before);
    // `BaseVehicle.Save`'s mount points still name them
    let sav = saved(again.world());
    for (id, seats) in ids.iter().zip(&before) {
        let points: Vec<_> = record(&sav, *id).base_vehicle.as_deref().unwrap().mount_points.iter().map(|m| (m.index, m.mountable_id.0)).collect();
        assert_eq!(points, (0..).zip(seats.iter().copied()).collect::<Vec<_>>());
    }
}

/// `CheckAndSpawnMountPoints`' `UpdateMountFlags`: nobody rides after a load, so a bike saved under its driver is free again.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_vehicle_saved_with_a_driver_loads_without_one() {
    use crate::base::flags;
    let ridden = flags::IN_USE | flags::RESERVED11 | flags::RESERVED17;
    let (mut sim, ids) = spawned();
    let car = spawn(sim.world_mut(), "assets/content/vehicles/modularcar/admin_prefabs/2_modules/car_2mod_01.prefab", 200.0);
    let ids = [ids[0], ids[3], car];
    for id in ids {
        let v = entity(sim.world(), id);
        flags::set(sim.world_mut(), v, ridden, true);
    }
    let mut again = boot(Some(saved(sim.world())));
    let left = ids.map(|id| flags::get(again.world(), entity(again.world(), id)) & ridden);
    assert_eq!(left, [0, 0, 0]);
    let car = entity(again.world(), car);
    assert!(!crate::vehicle::engine::car::seats(again.world_mut(), car).is_empty(), "a car with seats on its modules");
}

/// `CheckAndSpawnMountPoints`: a save that lacks them (ours made such ones) gets new ones, and a player sits down.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_vehicle_loaded_without_a_seat_gets_a_new_one() {
    let (mut sim, ids) = spawned();
    let before = seats(sim.world_mut(), &ids);
    let mut sav = saved(sim.world());
    // the mess table keeps one of its four
    let kept = before[1][2];
    sav.entities.retain(|r| uid(r) == kept || !parent_uid(r).is_some_and(|p| ids.contains(&p)) || !before.iter().flatten().any(|&s| s == uid(r)));
    let mut again = boot(Some(sav));
    let after = seats(again.world_mut(), &ids);
    assert_eq!(after.iter().map(Vec::len).collect::<Vec<_>>(), [2, 4, 1, 1, 2]);
    assert!(after[1].contains(&kept));
    let points = record(&saved(again.world()), ids[1]).base_vehicle.as_deref().unwrap().mount_points.iter().map(|m| (m.index, m.mountable_id.0 == kept)).collect::<Vec<_>>();
    assert_eq!(points, [(0, false), (1, false), (2, true), (3, false)]);

    let mut h = Harness::from_sim(again);
    h.join(1, A_ID);
    let me = player(&h, 1);
    h.wake(1, Vec3::new(0.0, HEIGHT, 1.0));
    let w = h.sim.world_mut();
    let seat = entity(w, after[0][0]);
    let at = crate::entity::bounds::position(w, seat).unwrap();
    crate::entity::antihack::teleport(w, me, Vec3::new(at.x, at.y, at.z + 1.0));
    let name_id = w.resource::<crate::truth::StringPool>().get("RPC_WantsMount");
    h.send(1, RpcMessage { entity: after[0][0], name_id, args: Vec::new() }.encode().unwrap());
    h.advance(std::time::Duration::from_millis(100));
    assert_eq!(crate::vehicle::mount::mounted_on(h.sim.world(), seat), Some(me));
}

/// Each floating city's save holds every seat its prefab spawns.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_floating_citys_save_holds_its_seats() {
    let mut sim = boot(None);
    let w = sim.world_mut();
    for (i, x) in (1..=4).zip([0.0, 1000.0, 2000.0, 3000.0]) {
        let path = format!("assets/bundled/prefabs/deepsea/deepsea_floatingcity{i}.prefab");
        let last = w.query::<&Networkable>().iter(w).map(|n| n.id.0).max().unwrap();
        spawn(w, &path, x);
        let prefabs = w.resource::<Prefabs>();
        let defs = w.resource::<ChildTemplates>().get(prefabs.id_of(&path).unwrap()).unwrap();
        let wanted = defs.iter().filter(|d| d.saved && !d.embedded && matches!(d.attach, Attach::Parent { .. }) && prefabs.get(d.prefab).is_some_and(|p| p.is("BaseMountable"))).count();
        let has = |r: &super::persist_aboard::Record| r.base_networkable.as_deref().and_then(|n| prefabs.get(n.prefab_id)).is_some_and(|p| p.is("BaseMountable"));
        let held = saved(w).entities.iter().filter(|r| uid(r) > last && r.parent.is_some() && has(r)).count();
        assert!(wanted > 40, "city {i}: {wanted}");
        assert_eq!(held, wanted, "city {i}");
    }
}
