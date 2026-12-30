//! A chassis a car lift lets go, on the real map: how its wheels were left decides its first step
//! (research/vehicles/wheelcollider.md § Kinematic; accept-more-v4's car 24854 let go five times).

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::physx_crane::place;
use crate::item_physics::physx::{Scene, cars, simulate};
use crate::math::Vec3;
use crate::sim::Sim;
use crate::vehicle::modular_car::lift_hold::{disable_physics, enable_physics};

const CHASSIS: &str = "assets/content/vehicles/modularcar/car_chassis_2module.entity.prefab";
/// 3.3 m above the ground.
const SPAWN: [u32; 7] = [0x4150_0000, 0x418f_f921, 0xc2f6_0000, 0, 0, 0, 0x3f80_0000];

struct Rig {
    sim: Sim,
    car: Entity,
    steps: u32,
}

impl Rig {
    fn new() -> Self {
        let mut sim = super::player_water::boot_with(|c| c.physx = true);
        let w = sim.world_mut();
        let prefab = w.resource::<crate::truth::Prefabs>().id_of(CHASSIS).unwrap();
        let car = crate::entity::spawn::create_entity(w, prefab, Vec3::new(0.0, 100.0, 0.0), Vec3::ZERO).unwrap();
        place(w, car, SPAWN);
        crate::vehicle::car_body_live::create(w, car);
        Rig { sim, car, steps: 0 }
    }

    fn run(&mut self, steps: u32) {
        for _ in 0..steps {
            self.steps += 1;
            self.sim.step(Duration::from_micros(62_500) * self.steps, Vec::new());
        }
    }

    fn pose(&self) -> [u32; 7] {
        let s = cars::state(self.sim.world(), self.car).expect("not in the scene");
        [s.p[0], s.p[1], s.p[2], s.q[0], s.q[1], s.q[2], s.q[3]].map(f32::to_bits)
    }

    /// Held for `steps` and put at `at`, as the lift's magnet moves it, for one more.
    fn hold(&mut self, steps: u32, at: [u32; 7]) {
        disable_physics(self.sim.world_mut(), self.car);
        self.run(steps);
        place(self.sim.world_mut(), self.car, at);
        self.run(3);
    }

    /// The lift's FixedUpdate follows the car's: let go, then the physics step. The body's velocity after it.
    fn let_go(&mut self) -> [u32; 3] {
        let w = self.sim.world_mut();
        enable_physics(w, self.car);
        let now = crate::determinism::start::time(w);
        simulate(w, now);
        cars::state(w, self.car).unwrap().v.map(f32::to_bits)
    }

    fn wheels_on(&self) -> bool {
        self.sim.world().non_send::<Scene>().cars.iter().find(|c| c.e == self.car).unwrap().enabled.iter().any(|&on| on)
    }
}

fn lowered(mut pose: [u32; 7]) -> [u32; 7] {
    pose[1] = (f32::from_bits(pose[1]) - 0.043_7).to_bits();
    pose
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_car_let_go_springs_from_where_it_is_held() {
    let first = |fall: u32| {
        let mut r = Rig::new();
        r.run(60);
        let at = lowered(r.pose());
        if fall > 0 {
            place(r.sim.world_mut(), r.car, SPAWN);
            r.run(fall);
        }
        // past PhysX's 1 s low speed timers, short of CarPhysics' 10 s
        r.hold(40, at);
        assert!(r.wheels_on());
        r.let_go()
    };
    let (rested, falling) = (first(0), first(6));
    assert!(f32::from_bits(rested[1]) > 0.0, "the springs lift it: {rested:08x?}");
    assert_eq!(rested, falling, "how it moved before the lift took it doesn't count");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_car_the_lift_moves_after_ten_seconds_is_let_go_without_wheels() {
    let mut r = Rig::new();
    r.run(60);
    let at = lowered(r.pose());
    r.hold(200, at);
    assert!(!r.wheels_on(), "moved, it is awake, and last moved long ago");
    let v = r.let_go();
    // one step of gravity under the 0.25 damping: vanilla's 5.528338 -> 5.4906163 m
    assert_eq!(v.map(f32::from_bits), [0.0, -9.81 * 0.0625 * (1.0 - 0.25 * 0.0625), 0.0]);
    r.run(1);
    assert!(r.wheels_on());
}
