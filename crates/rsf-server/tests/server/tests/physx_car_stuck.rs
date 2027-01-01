//! A fast car inside something solid goes back to where it last stood free (ModularCar.VehicleFixedUpdate).

use std::time::Duration;

use crate::item_physics::physx::cars;
use crate::math::Vec3;

const CHASSIS: &str = "assets/content/vehicles/modularcar/car_chassis_2module.entity.prefab";

/// The car's height above the ground and its speed one step after it was put half a metre into the ground at `speed`
/// forward, from a free fall 50 m up.
fn after(speed: f32) -> (f32, f32) {
    let mut sim = super::player_water::boot_with(|c| c.physx = true);
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(CHASSIS).unwrap();
    let ground = crate::world::terrain_meta_maps::height_map(w).unwrap().height(0.0, 0.0);
    let car = crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, ground + 50.0, 0.0), Vec3::ZERO).unwrap();
    let step = |sim: &mut crate::sim::Sim, i: u32| sim.step(Duration::from_micros(62_500) * i, Vec::new());
    for i in 1..=4 {
        step(&mut sim, i);
    }
    cars::with_car(sim.world_mut(), car, |px, c| {
        px.set_body_pose(c.id, [0.0, ground - 0.6, 0.0, 0.0, 0.0, 0.0, 1.0], true);
        px.set_velocity(c.id, [0.0, 0.0, speed], [0.0; 3]);
    })
    .expect("not in the scene");
    step(&mut sim, 5);
    let s = cars::state(sim.world(), car).unwrap();
    (s.p[1] - ground, s.v.iter().map(|x| x * x).sum::<f32>().sqrt())
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_fast_car_in_the_ground_goes_back_at_rest() {
    let (height, speed) = after(20.0);
    assert!(height > 45.0 && speed < 1.0, "{height} m up at {speed} m/s");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_slow_car_in_the_ground_stays() {
    let (height, _) = after(10.0);
    assert!(height < 5.0, "{height} m up");
}
