//! A chassis a car lift lets go, on the real map: how its wheels were left decides its first step
//! (research/vehicles/wheelcollider.md § Kinematic; accept-more-v4's car 24854 let go five times).

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::physx_crane::place;
use crate::item_physics::physx::{Scene, cars, simulate};
use crate::math::Vec3;
use crate::sim::Sim;
use crate::vehicle::modular_car::lift_hold::{disable_physics, enable_physics, is_kinematic};
use super::car_lift_car;
use super::damage_fixture::player;
use super::harness::Harness;

const LIFT: &str = "assets/prefabs/deployable/modular car lift/electrical.modularcarlift.deployed.prefab";
const COCKPIT: &str = "assets/content/vehicles/modularcar/module_entities/1module_cockpit.prefab";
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

/// The wheels wake a held car every third step. accept-commands-v2's car 24941 got its modules on the lift: vanilla's
/// was asleep when CarPhysics last saw it held, so it sprang on release; ours, a step late, went to sleep.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_held_cars_sleep_cycle_survives_its_modules() {
    let mut r = Rig::new();
    r.run(6);
    disable_physics(r.sim.world_mut(), r.car);
    let w = r.sim.world_mut();
    let at = w.get::<crate::entity::Transform>(r.car).unwrap().position;
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(COCKPIT).unwrap();
    r.run(12);
    let mut asleep = Vec::new();
    let mut watch = |r: &mut Rig, steps: usize| {
        for _ in 0..steps {
            r.run(1);
            asleep.push(cars::state(r.sim.world(), r.car).unwrap().sleeping);
        }
    };
    watch(&mut r, 12);
    // as it wakes, and one step later
    for _ in 0..2 {
        let cockpit = car_lift_car::spawn(r.sim.world_mut(), prefab, at, Some(r.car));
        crate::vehicle::car_body_live::attach(r.sim.world_mut(), r.car, cockpit);
        watch(&mut r, 4);
    }
    assert_eq!(asleep[..3].iter().sum::<u32>(), 1, "{asleep:?}");
    assert!(asleep.windows(4).all(|w| w[0] == w[3]), "{asleep:?}");
}

/// accept-commands-v2's car 24941 got its modules on the lift: let go, its actor kept the bare chassis's mass frame.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_car_given_a_module_on_the_lift_is_let_go_with_its_new_mass_frame() {
    let frame = |r: &Rig| {
        let s = r.sim.world().non_send::<Scene>();
        let m = s.world.mass_frame(s.cars.iter().find(|c| c.e == r.car).unwrap().id);
        (m.mass, m.inertia, m.com_pose)
    };
    let mut r = Rig::new();
    r.run(60);
    disable_physics(r.sim.world_mut(), r.car);
    r.run(3);
    let bare = frame(&r);
    let w = r.sim.world_mut();
    let at = w.get::<crate::entity::Transform>(r.car).unwrap().position;
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(COCKPIT).unwrap();
    let cockpit = car_lift_car::spawn(w, prefab, at, Some(r.car));
    crate::vehicle::car_body_live::attach(w, r.car, cockpit);
    r.run(3);
    enable_physics(r.sim.world_mut(), r.car);
    let body = r.sim.world().get::<crate::vehicle::engine::Engine>(r.car).unwrap().0.car.body.clone();
    let (now, want) = (frame(&r), body.cmass.p);
    assert_ne!(now, bare);
    assert_eq!(now.2[..3], [want.x, want.y, want.z]);
    let i = body.inertia();
    for (a, b) in now.1.into_iter().zip([i.x, i.y, i.z]) {
        assert!((a - b).abs() <= b * 1e-6, "{:?} against {i:?}", now.1);
    }
    enable_physics(r.sim.world_mut(), r.car);
    assert_eq!(frame(&r), now);
}

/// A joined player's server with a real lift under a chassis with a cockpit: the lift grabs it by itself, the player
/// takes a seat, the lift lets go.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_player_who_mounts_a_long_held_car_falls_one_step_before_it_springs() {
    let mut r = Rig::new();
    r.run(60);
    let mut h = Harness::from_sim(r.sim);
    let step = |h: &mut Harness, n: u32| (0..n).for_each(|_| drop(h.advance(Duration::from_micros(62_500))));
    h.now = Duration::from_micros(62_500) * r.steps;
    h.join(1, 7);
    let (me, car) = (player(&h, 1), r.car);
    let w = h.sim.world_mut();
    let at = w.get::<crate::entity::Transform>(car).unwrap().position;
    let id_of = |w: &World, path: &str| w.resource::<crate::truth::Prefabs>().id_of(path).unwrap();
    let cockpit = car_lift_car::spawn(w, id_of(w, COCKPIT), at, Some(car));
    let uid = car_lift_car::id(w, cockpit);
    crate::vehicle::attached_modules::set_attached(w, car, &[uid]);
    crate::entity::colliders::rebuild_colliders(w, car);
    car_lift_car::spawn(w, id_of(w, LIFT), Vec3::new(at.x, at.y - 0.6, at.z), None);
    step(&mut h, 200);
    assert!(is_kinematic(h.sim.world(), car), "the lift holds it");
    let wheels = |h: &Harness| h.sim.world().non_send::<Scene>().cars.iter().find(|c| c.e == car).unwrap().enabled.contains(&true);
    assert!(!wheels(&h), "held more than 10 s");
    let w = h.sim.world_mut();
    let (seat, _) = crate::vehicle::base_vehicle::all_mount_points(w, car)[0];
    crate::vehicle::mount::mount_player(w, me, seat, at);
    let mut fell = 0;
    for _ in 0..20 {
        step(&mut h, 1);
        if is_kinematic(h.sim.world(), car) {
            continue;
        }
        if wheels(&h) {
            break;
        }
        fell += 1;
    }
    assert_eq!(fell, 1);
    assert!(wheels(&h));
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
