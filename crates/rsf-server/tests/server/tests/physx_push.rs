//! `RPC_WantsPush` from a joined player moves the vehicle's PhysX body, on the real map.

use std::sync::MutexGuard;
use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Payload, RpcMessage};

use super::damage_fixture::player;
use super::harness::Harness;
use super::physx_crane::place;
use super::physx_player_boat::{BOAT, HULL, one_scene};
use crate::base::flags::{self, RESERVED7};
use crate::entity::player::{Player, model_flags};
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;

const ROWBOAT: &str = "assets/content/vehicles/boats/rowboat/rowboat.prefab";
const CHASSIS: &str = "assets/content/vehicles/modularcar/car_chassis_2module.entity.prefab";
const MINICOPTER: &str = "assets/content/vehicles/minicopter/minicopter.entity.prefab";
const PEDAL_BIKE: &str = "assets/content/vehicles/bikes/pedalbike.prefab";
/// Gentle ground, and open sea.
const LAND: [f32; 2] = [13.0, -123.0];
const SEA: [f32; 2] = [-700.0, 0.0];
const FIXED: Duration = Duration::from_micros(62_500);
const UPRIGHT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const CAPSIZED: [f32; 4] = [0.0, 0.0, 1.0, 0.0];

/// Gotcha: `h` drops before `_lock`.
struct Rig {
    h: Harness,
    _lock: MutexGuard<'static, ()>,
    vehicle: Entity,
}

fn rig(make: impl FnOnce(&mut bevy_ecs::prelude::World) -> Entity) -> Rig {
    let lock = one_scene();
    let mut h = Harness::from_sim(super::physx_player_boat::boot());
    crate::determinism::start::install_start_invokes(h.sim.world_mut());
    h.join(1, 7);
    let at = h.sim.world().get::<Transform>(player(&h, 1)).unwrap().position;
    h.wake(1, at);
    let vehicle = make(h.sim.world_mut());
    let mut r = Rig { h, _lock: lock, vehicle };
    r.run(80);
    r
}

/// `path` dropped from `above` the ground at [`LAND`].
fn on_land(path: &str, q: [f32; 4], above: f32) -> Rig {
    rig(|w| {
        let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
        let y = w.resource::<crate::world::WorldInfo>().height.height(LAND[0], LAND[1]) + above;
        let e = crate::entity::spawn::create_entity(w, prefab, Vec3::new(LAND[0], y, LAND[1]), Vec3::ZERO).unwrap();
        place(w, e, [LAND[0], y, LAND[1], q[0], q[1], q[2], q[3]].map(f32::to_bits));
        if path != ROWBOAT {
            crate::vehicle::car_body_live::create(w, e);
        }
        e
    })
}

impl Rig {
    fn run(&mut self, steps: u32) {
        for _ in 0..steps {
            self.h.advance(FIXED);
        }
    }

    fn pose(&self) -> (rsf_physics::Vec3, rsf_physics::Quat) {
        crate::entity::bounds::world_frame(self.h.sim.world(), self.vehicle)
    }

    fn up(&self) -> f32 {
        self.pose().1.rotate(rsf_physics::Vec3::UP).y
    }

    /// The player on the ground `away` m behind (−z), facing it, pushes a vehicle at rest; how far it went in `steps`.
    fn push(&mut self, away: f32, side: f32, steps: u32) -> rsf_physics::Vec3 {
        let (at, _) = self.pose();
        let p = player(&self.h, 1);
        let w = self.h.sim.world_mut();
        w.get_mut::<Transform>(p).unwrap().position = Vec3::new(at.x + side, at.y, at.z - away);
        let mut pusher = w.get_mut::<Player>(p).unwrap();
        pusher.model_state.flags |= model_flags::ON_GROUND;
        pusher.body_rotation = rsf_physics::Quat::IDENTITY;
        flags::set(w, self.vehicle, RESERVED7, true);
        let name_id = w.resource::<crate::truth::StringPool>().get("RPC_WantsPush");
        let entity = w.get::<Networkable>(self.vehicle).unwrap().id.0;
        let before = w.get::<crate::metabolism::Metabolism>(p).unwrap().calories.value;
        self.h.send(1, RpcMessage { entity, name_id, args: vec![] }.encode().unwrap());
        let after = self.h.sim.world().get::<crate::metabolism::Metabolism>(p).unwrap().calories.value;
        assert_eq!(before - after, 3.0, "the push went through");
        self.run(steps);
        self.pose().0 - at
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pushed_rowboat_slides_the_way_the_pusher_faces() {
    let mut r = on_land(ROWBOAT, UPRIGHT, 1.0);
    let d = r.push(3.0, 0.0, 4);
    assert!(d.z > 0.5 && d.x.abs() < d.z, "moved {d:?}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pushed_car_rolls_away() {
    let mut r = on_land(CHASSIS, UPRIGHT, 1.5);
    let d = r.push(3.0, 0.0, 4);
    assert!(d.z > 0.5 && d.x.abs() < d.z, "moved {d:?}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pushed_bike_rolls_away() {
    let mut r = on_land(PEDAL_BIKE, UPRIGHT, 1.0);
    let d = r.push(2.0, 0.0, 4);
    assert!(d.z > 0.5 && d.x.abs() < d.z, "moved {d:?}");
}

/// `BaseHelicopter.VehicleFixedUpdate`: no `ApplyHandbrake` until `timeSinceLastPush` is over 2 s.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pushed_minicopter_has_its_handbrake_off_for_two_seconds() {
    let mut r = on_land(MINICOPTER, UPRIGHT, 0.5);
    let flight = |r: &Rig| r.h.sim.world().get::<crate::vehicle::engine::Engine>(r.vehicle).unwrap().0.heli.flight;
    // A sleeping one has its wheels off and no handbrake either.
    let run_awake = |r: &mut Rig, steps: u32| {
        for _ in 0..steps {
            crate::item_physics::physx::car_hold::wake(r.h.sim.world_mut(), r.vehicle);
            r.run(1);
        }
    };
    r.push(3.0, 0.0, 0);
    let pushed = flight(&r);
    run_awake(&mut r, 30);
    assert_eq!(flight(&r), pushed, "ApplyHandbrake ran within 2 s of the push");
    run_awake(&mut r, 4);
    assert_ne!(flight(&r), pushed, "and runs after them");
}

/// `mass * 5` for up to 1000 kg.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pushed_player_boat_drifts_off() {
    let mut r = rig(|w| {
        let at = Vec3::new(SEA[0], 0.0, SEA[1]);
        let hull = crate::entity::spawn::create_entity(w, HULL, at, Vec3::ZERO).unwrap();
        crate::building::skin::update_skin(w, hull, true);
        let boat = crate::entity::spawn::create_entity(w, BOAT, at, Vec3::ZERO).unwrap();
        crate::combat::health_port::set_health_and_send(w, hull, 100.0);
        crate::vehicle::player_boat::init(w, boat, &[hull], &[], rsf_physics::v3(1.5, 1.4, 1.5));
        assert!(crate::combat::health_port::get_health(w, boat) > 0.0);
        boat
    });
    let d = r.push(3.5, 0.0, 8);
    assert!(d.z > 0.5 && d.x.abs() < d.z, "moved {d:?}");
}

/// `AddRelativeTorque` and, for 3 s, `FlipMonitor`, on a live server's fixed-time list: no lockstep start made one.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_push_turns_a_capsized_rowboat_over() {
    let mut r = on_land(ROWBOAT, CAPSIZED, 2.0);
    assert!(r.up() < 0.0, "rests upside down: up.y {}", r.up());
    r.h.sim.world_mut().remove_resource::<crate::entity::invoke_fixed::InvokeHandlerFixedTime>();
    let flipping = |r: &Rig| crate::entity::invoke_fixed::invoking(r.h.sim.world(), r.vehicle, crate::vehicle::push_action::FLIP_MONITOR);
    r.push(0.0, 2.5, 8);
    assert!(flipping(&r), "FlipMonitor runs");
    r.run(40);
    assert!(r.up() > 0.5, "up.y {} after 3 s", r.up());
    r.run(8);
    assert!(!flipping(&r), "FlipMonitor ends past 3 s");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_push_rolls_a_capsized_car() {
    let spin = |r: &mut Rig, side| {
        r.push(0.0, side, 1);
        crate::item_physics::physx::cars::state(r.h.sim.world(), r.vehicle).unwrap().w[2]
    };
    let mut r = on_land(CHASSIS, CAPSIZED, 2.0);
    assert!(r.up() < 0.0, "rests upside down: up.y {}", r.up());
    let on_ground = spin(&mut r, 2.5);
    assert!(on_ground > 0.5, "{on_ground} rad/s against the ground");
    // still falling when pushed: no contact takes the spin
    for side in [2.5, -2.5] {
        drop(r);
        r = on_land(CHASSIS, CAPSIZED, 2.0);
        let y = r.pose().0.y + 60.0;
        let at = [LAND[0], y, LAND[1], CAPSIZED[0], CAPSIZED[1], CAPSIZED[2], CAPSIZED[3]];
        place(r.h.sim.world_mut(), r.vehicle, at.map(f32::to_bits));
        r.run(1);
        let free = spin(&mut r, side);
        assert!(free * side.signum() > 3.0, "{free} rad/s, pushed from {side}");
    }
}
