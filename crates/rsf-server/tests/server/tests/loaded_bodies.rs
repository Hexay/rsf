//! A booted save's Rigidbodies on a live server, on the real map.

use std::path::Path;
use std::time::Duration;

use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;

use crate::Sim;
use crate::entity::{NetId, NetIndex, Transform};
use crate::item_physics::physx::{PhysxBody, Scene};

const ENTRY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/regress/det-ai-short");
const FRAME: Duration = Duration::from_millis(16);
/// Afloat by the shore: vanilla's drifts 1 m in its first 4 s.
const ROWBOAT: u64 = 11747;
const CORPSE: u64 = 21406;
const CAR: u64 = 11886;
/// Two pedal bikes, a trike, two cars and two chassis on slopes: vanilla's saves minutes after a load have each within
/// 5 cm of its place (tow-horse-v1, accept-boats-v7b, horse-hitch-v1).
const PARKED: [u64; 7] = [11712, 11716, 11707, 11914, 11994, 11856, 11938];

fn boot() -> Sim {
    let mut sim = super::player_water::boot_with(|c| {
        c.map = Path::new(ENTRY).join("proceduralmap.2000.2026.289.map");
        c.save = Some(Path::new(ENTRY).join("world.sav"));
        c.combat = Some(Path::new(ENTRY).join("../../combat/26139947/combat.json"));
        c.physx = true;
        c.determ.start_follows = true;
    });
    crate::determinism::start::install_free(sim.world_mut());
    sim
}

fn entity(w: &World, uid: u64) -> Entity {
    w.resource::<NetIndex>().0[&NetId(uid)]
}

fn at(w: &World, e: Entity) -> [f32; 2] {
    let p = w.get::<Transform>(e).unwrap().position;
    [p.x, p.z]
}

fn body(w: &World, e: Entity) -> (u32, bool) {
    match w.get::<PhysxBody>(e) {
        Some(&PhysxBody::Live { id, asleep }) => (id, asleep),
        b => panic!("not in the scene: {b:?}"),
    }
}

fn run(sim: &mut Sim, now: &mut Duration, secs: f32) {
    while *now < Duration::from_secs_f32(secs) {
        *now += FRAME;
        sim.step(*now, Vec::new());
    }
}

#[test]
#[ignore = "needs out/regress/det-ai-short, out/truth/26139947 and out/physics/26139947"]
fn a_saved_boat_drifts_until_its_buoyancy_sleeps_it() {
    let mut sim = boot();
    let e = entity(sim.world(), ROWBOAT);
    let from = at(sim.world(), e);
    let mut now = Duration::ZERO;
    run(&mut sim, &mut now, 5.5);
    let [x, z] = at(sim.world(), e);
    let drift = (x - from[0]).hypot(z - from[1]);
    assert!(!body(sim.world(), e).1, "asleep before 6 s in the water");
    assert!(drift > 0.05, "drifted {drift} m");
    // CheckSleepState runs every 5 +- 1 s
    run(&mut sim, &mut now, 14.0);
    assert!(body(sim.world(), e).1, "still awake");
    let rest = at(sim.world(), e);
    run(&mut sim, &mut now, 18.0);
    assert_eq!(at(sim.world(), e), rest);
}

/// CarPhysics brakes a driverless vehicle only 2 s after its last push, and one never pushed was pushed at `Time.time` 0.
#[test]
#[ignore = "needs out/regress/det-ai-short, out/truth/26139947 and out/physics/26139947"]
fn parked_vehicles_stay_where_they_were_saved() {
    let mut sim = boot();
    let all = PARKED.map(|uid| entity(sim.world(), uid));
    let from = all.map(|e| at(sim.world(), e));
    let mut now = Duration::ZERO;
    run(&mut sim, &mut now, 15.0);
    let moved: Vec<(u64, f32)> = std::iter::zip(PARKED, std::iter::zip(all, from))
        .map(|(uid, (e, [x, z]))| {
            let [now_x, now_z] = at(sim.world(), e);
            (uid, (now_x - x).hypot(now_z - z))
        })
        .collect();
    println!("moved: {moved:?}");
    assert!(moved.iter().all(|m| m.1 < 0.05), "{moved:?}");
}

/// The file holds the rowboat before the car before the corpse.
#[test]
#[ignore = "needs out/regress/det-ai-short, out/truth/26139947 and out/physics/26139947"]
fn saved_bodies_enter_the_scene_in_file_order() {
    let mut sim = boot();
    let mut now = Duration::ZERO;
    run(&mut sim, &mut now, 0.2);
    let w = sim.world();
    let car = entity(w, CAR);
    let car = w.non_send::<Scene>().cars.iter().find(|c| c.e == car).expect("car").id;
    let ids = [body(w, entity(w, ROWBOAT)).0, car, body(w, entity(w, CORPSE)).0];
    assert!(ids.is_sorted(), "{ids:?}");
}

/// det-gather-backpack f824: the landing's `Signal.PhysImpact`.
#[test]
#[ignore = "needs out/regress/det-ai-short, out/truth/26139947 and out/physics/26139947"]
fn a_dropped_item_signals_its_landing() {
    let mut sim = boot();
    let w = sim.world_mut();
    let p = w.get::<Transform>(entity(w, CORPSE)).unwrap().position;
    let scrap = crate::gather::give::create(w, super::pickup_rules::SCRAP, 3).unwrap();
    let e = crate::entity::world_item::drop(w, scrap, crate::math::Vec3::new(p.x + 1.0, p.y + 1.5, p.z)).unwrap();
    let mut now = Duration::ZERO;
    run(&mut sim, &mut now, 2.0);
    let fx = sim.world().get::<crate::item_physics::effects::PhysicsEffects>(e).unwrap();
    assert!(fx.last_effect > 0.0, "{fx:?}");
}

#[test]
#[ignore = "needs out/regress/det-ai-short, out/truth/26139947 and out/physics/26139947"]
fn a_saved_corpse_is_launched_as_a_fresh_one() {
    let sim = boot();
    let e = entity(sim.world(), CORPSE);
    match sim.world().get::<PhysxBody>(e) {
        Some(&PhysxBody::Pending { v, asleep: false, .. }) => assert!(v[1] > 0.0, "{v:?}"),
        b => panic!("not launched: {b:?}"),
    }
}
