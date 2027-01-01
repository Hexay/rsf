//! Collision damage of the other ground vehicles, and what running over somebody does to the vehicle
//! (`GroundVehicle.OnHurtTriggerOccupant`). `RUST_LOG=rsf_server::item_physics::physx::ground_collision=debug` names each touch.

use bevy_ecs::prelude::Entity;
use rsf_physics::v3;
use rsf_vehicle::input::button::FORWARD;

use super::harness::B_ID;
use super::physx_crash::{CAR, drive, healths, into_a_wall, wall_ahead};
use super::physx_horse::Rider;
use super::physx_player_boat::one_scene;
use crate::combat::state::health;
use crate::entity::bounds::world_frame;
use crate::math::Vec3;

const PEDAL_BIKE: &str = "assets/content/vehicles/bikes/pedalbike.prefab";
const SIDECAR: &str = "assets/content/vehicles/bikes/motorbike_sidecar.prefab";
const CRANE: &str = "assets/content/vehicles/crane_magnet/magnetcrane.entity.prefab";
const CATAPULT: &str = "assets/content/vehicles/siegeweapons/catapult/catapult.entity.prefab";
const BALLISTA: &str = "assets/content/vehicles/siegeweapons/ballista/ballista.entity.prefab";
const RAM: &str = "assets/content/vehicles/siegeweapons/batteringram/batteringram.entity.prefab";
const HORSE: &str = "assets/content/vehicles/horse/ridablehorse.prefab";

fn log() {
    let filter = std::env::var("RUST_LOG").unwrap_or_else(|_| "error".into());
    let _ = tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false).with_test_writer().try_init();
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pedal_bike_ridden_into_a_wall_is_damaged() {
    let (speed, lost, _) = into_a_wall(PEDAL_BIKE, "pedal bike, wall");
    assert!(speed > 2.0 && lost[0] > 0.0, "no damage at {speed} m/s");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_sidecar_bike_driven_into_a_wall_is_damaged() {
    let (speed, lost, _) = into_a_wall(SIDECAR, "sidecar bike, wall");
    assert!(speed > 3.0 && lost[0] > 0.0, "no damage at {speed} m/s");
}

/// What each loses falling 0.3 m upright and 8 m rolled by `roll`: their brakes hold them against any shove.
/// Both were just attacked, or a crane would heal itself in the same tick.
fn dropped(prefab: &str, roll: f32) -> [f32; 2] {
    log();
    let _lock = one_scene();
    let mut r = Rider::on(CAR);
    let at = r.at().position;
    let lost = [(12.0, 0.3, 0.0), (-14.0, 8.0, roll)].map(|(x, up, roll)| {
        let w = r.h.sim.world_mut();
        let ground = w.resource::<crate::world::WorldInfo>().height.height(at.x + x, at.z);
        let id = w.resource::<crate::truth::Prefabs>().id_of(prefab).expect(prefab);
        r.horse = crate::entity::spawn::create_entity(w, id, Vec3::new(at.x + x, ground + up, at.z), Vec3::new(0.0, 0.0, roll)).unwrap();
        crate::combat::hurt::set_just_attacked(w, r.horse);
        let before = healths(&mut r)[0];
        r.hold(0, 48);
        before - healths(&mut r)[0]
    });
    println!("\nmeasured fall of {prefab}: lost {} from 0.3 m, {} from 8 m", lost[0], lost[1]);
    lost
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_crane_that_falls_is_damaged() {
    let [low, high] = dropped(CRANE, 0.0);
    assert!(high > low, "{low} and {high}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_siege_weapon_that_falls_is_damaged() {
    for prefab in [CATAPULT, BALLISTA, RAM] {
        let [low, high] = dropped(prefab, 90.0);
        assert!(high > low, "{prefab}: {low} and {high}");
    }
}

/// On the ground `metres` ahead of the car.
fn ahead(r: &Rider, metres: f32) -> Vec3 {
    let w = r.h.sim.world();
    let (at, rot) = world_frame(w, r.horse);
    let at = at + rot.rotate(v3(0.0, 0.0, metres));
    Vec3::new(at.x, w.resource::<crate::world::WorldInfo>().height.height(at.x, at.z) + 0.05, at.z)
}

/// The car's speed as it hurt `victim` and a step later.
fn run_over(r: &mut Rider, victim: Entity, what: &str) -> (f32, f32) {
    let whole = health(r.h.sim.world(), victim);
    let start = r.at().position.z;
    for _ in 0..96 {
        r.hold(FORWARD, 1);
        let w = r.h.sim.world();
        if w.get_entity(victim).is_err() || health(w, victim) < whole - 1.0 {
            break;
        }
    }
    let (speed, driven, left) = (r.speed(), r.at().position.z - start, health(r.h.sim.world(), victim));
    r.hold(FORWARD, 1);
    let after = r.speed();
    println!("\nmeasured run over {what}: {speed:.2} to {after:.2} m/s after {driven:.1} m, {left} of {whole} left");
    assert!(left < whole - 1.0, "never hurt");
    (speed, after)
}

/// 100 kg of 1.25 times its speed, off the car's own momentum.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn running_over_a_player_slows_the_car() {
    log();
    let _lock = one_scene();
    let mut r = Rider::on(CAR);
    crate::vehicle::engine::add_fuel(r.h.sim.world_mut(), r.horse, 100);
    r.h.join(2, B_ID);
    let at = ahead(&r, 15.0);
    r.h.wake(2, at);
    let w = r.h.sim.world_mut();
    let p = w.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(2)];
    crate::entity::antihack::teleport(w, p, at);
    crate::combat::health_port::set_health(w, p, 100.0);
    let (before, after) = run_over(&mut r, p, "a player");
    assert!(before > 3.0 && after < before, "{before} to {after} m/s");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn running_over_a_horse_nearly_stops_the_car() {
    log();
    let _lock = one_scene();
    let mut r = Rider::on(CAR);
    crate::vehicle::engine::add_fuel(r.h.sim.world_mut(), r.horse, 100);
    let at = ahead(&r, 20.0);
    let w = r.h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(HORSE).expect(HORSE);
    let horse = crate::entity::spawn::create_entity(w, id, at, Vec3::ZERO).unwrap();
    println!("\nmeasured horse: {:?} kg", crate::item_physics::physx::push::body(w, horse).map(|b| b.mass));
    let (before, after) = run_over(&mut r, horse, "a horse");
    assert!(before > 3.0 && after < before * 0.5, "{before} to {after} m/s");
}

/// A blow is dealt on the next tick that is due, at most every 0.33 s.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_car_hurt_again_waits_a_third_of_a_second() {
    let _lock = one_scene();
    let mut r = Rider::on(CAR);
    wall_ahead(&mut r, 25.0);
    drive(&mut r, "car, wall, then again");
    let (e, mut times) = (r.horse, Vec::new());
    for i in 0..32 {
        let before = healths(&mut r);
        let w = r.h.sim.world_mut();
        crate::vehicle::ground_damage::queue(w, e, e, 500_000.0);
        r.hold(0, 1);
        if healths(&mut r) != before {
            times.push(i);
        }
    }
    println!("\nmeasured blows at ticks {times:?}");
    assert!(times.len() >= 4 && times.windows(2).all(|t| t[1] - t[0] == 6), "{times:?}");
}
