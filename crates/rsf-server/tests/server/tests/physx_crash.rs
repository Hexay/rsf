//! Ground vehicles driven into a stone wall and a rock of the map: collision damage on a live server (`rsf.physx.rides`).

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, v3};
use rsf_vehicle::input::button::FORWARD;

use super::physx_horse::Rider;
use super::physx_player_boat::one_scene;
use crate::entity::Transform;
use crate::math::Vec3;

pub const CAR:&str = "assets/content/vehicles/modularcar/admin_prefabs/2_modules/car_2mod_01.prefab";
const MOTORBIKE: &str = "assets/content/vehicles/bikes/motorbike.prefab";
const SNOWMOBILE: &str = "assets/content/vehicles/snowmobiles/snowmobile.prefab";
const WALL: &str = "assets/prefabs/building/wall.external.high.stone/wall.external.high.stone.prefab";

pub fn wall_ahead(r: &mut Rider, metres: f32) {
    let at = r.at().position;
    let w = r.h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(WALL).expect(WALL);
    crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y, at.z + metres), Vec3::ZERO).unwrap();
    r.hold(0, 4);
}

/// A level run of 25 m at a rock of the map: where it starts and the way to face (degrees).
fn run_at_a_rock(w: &World) -> (Vec3, f32) {
    let info = w.resource::<crate::world::WorldInfo>();
    let names = w.resource::<crate::truth::StringPool>();
    let physics = &w.resource::<crate::physics::Physics>().world;
    let rocks = info.prefabs.iter().filter(|p| names.name(p.id).contains("/rock"));
    for p in rocks {
        let at = &p.position;
        for turn in 0..8u8 {
            let yaw = f32::from(turn) * 45.0;
            let (s, c) = yaw.to_radians().sin_cos();
            let (x, z) = (at.x - s * 30.0, at.z - c * 30.0);
            let y = info.height.height(x, z);
            let level = (1..=5u8).all(|i| (info.height.height(x + s * f32::from(i) * 5.0, z + c * f32::from(i) * 5.0) - y).abs() < 0.5);
            let hit = physics.raycast(v3(x, y + 1.0, z), v3(s, 0.0, c), 40.0, &QueryFilter::default());
            if y > 3.0 && level && hit.is_some_and(|h| h.distance > 20.0) {
                return (Vec3::new(x, y + 0.3, z), yaw);
            }
        }
    }
    panic!("no level run at a rock");
}

/// Its own health, then its modules'.
pub fn healths(r:&mut Rider) -> Vec<f32> {
    let w = r.h.sim.world_mut();
    let modules = crate::vehicle::attached_modules::attached(w, r.horse);
    [r.horse].into_iter().chain(modules).map(|e| crate::combat::state::health(w, e)).collect()
}

/// Full throttle till something is hurt, 12 s at most: the speed before the hit, what each lost, what the driver lost.
pub fn drive(r:&mut Rider, what: &str) -> (f32, Vec<f32>, f32) {
    crate::vehicle::engine::add_fuel(r.h.sim.world_mut(), r.horse, 100);
    let (before, rider) = (healths(r), r.health(r.player));
    let (mut fastest, mut last) = (0.0f32, 0.0f32);
    for _ in 0..192 {
        last = r.speed();
        fastest = fastest.max(last);
        r.hold(FORWARD, 1);
        if r.h.sim.world().get_entity(r.horse).is_err() || healths(r) != before || (fastest > 3.0 && r.speed() < 0.3) {
            break;
        }
    }
    r.hold(0, 8);
    let lost: Vec<f32> = before.iter().zip(healths(r)).map(|(a, b)| a - b).collect();
    let hurt = rider - r.health(r.player);
    println!("\nmeasured crash {what}: fastest {fastest:.2} m/s, last {last:.2}, health before {before:?}, lost {lost:?}, driver lost {hurt:.1}");
    (fastest, lost, hurt)
}

pub fn into_a_wall(prefab: &str, what: &str) -> (f32, Vec<f32>, f32) {
    let _lock = one_scene();
    let mut r = Rider::on(prefab);
    wall_ahead(&mut r, 25.0);
    drive(&mut r, what)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_car_driven_into_a_wall_is_damaged() {
    let (speed, lost, _) = into_a_wall(CAR, "car, wall");
    assert!(speed > 3.0, "never drove: {speed}");
    assert!(lost.iter().any(|&l| l > 0.0), "no damage at {speed} m/s");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_car_driven_into_a_rock_is_damaged() {
    let _lock = one_scene();
    let mut r = Rider::on(CAR);
    let (at, yaw) = run_at_a_rock(r.h.sim.world());
    r.h.sim.world_mut().get_mut::<Transform>(r.horse).unwrap().rotation = Vec3::new(0.0, yaw, 0.0);
    r.put(at);
    r.hold(0, 16);
    let (speed, lost, _) = drive(&mut r, "car, rock");
    assert!(speed > 3.0, "never drove: {speed}");
    assert!(lost.iter().any(|&l| l > 0.0), "no damage at {speed} m/s");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_motorbike_driven_into_a_wall_is_damaged() {
    let (speed, lost, _) = into_a_wall(MOTORBIKE, "motorbike, wall");
    assert!(speed > 3.0 && lost[0] > 0.0, "no damage at {speed} m/s");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_snowmobile_driven_into_a_wall_is_damaged() {
    let (speed, lost, _) = into_a_wall(SNOWMOBILE, "snowmobile, wall");
    assert!(speed > 3.0 && lost[0] > 0.0, "no damage at {speed} m/s");
}
