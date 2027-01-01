//! What a driven bike and car tell the clients of their wheels: `BikeUpdate`, `ModularCarUpdate` and the entity's message.
//! `DriveWheelVelocity` is radians a second: vanilla's wheels turn 2.9 to 3.3 of them per m/s (out/botfarm/wheels-drive-v1).

use rsf_vehicle::input::button::{BACKWARD, DUCK, FIRE_SECONDARY, FORWARD, RIGHT};

use super::physx_horse::Rider;
use super::physx_player_boat::one_scene;
use crate::entity::save::{SaveInfo, save};
use crate::net::NetCommand;
use crate::sim::SimTime;

const MOTORBIKE: &str = "assets/content/vehicles/bikes/motorbike.prefab";
const PEDAL_BIKE: &str = "assets/content/vehicles/bikes/pedalbike.prefab";
const CAR: &str = "assets/content/vehicles/modularcar/admin_prefabs/2_modules/car_2mod_01.prefab";

/// The last update's steer angle and drive wheel speed, which stand at these bytes of its arguments.
pub(super) fn sent(r: &Rider, out: &[NetCommand], rpc: &str, at: [usize; 2]) -> (f32, f32) {
    let w = r.h.sim.world();
    let (entity, name) = (crate::deployable::ctx::net_id(w, r.horse), w.resource::<crate::truth::StringPool>().get(rpc));
    let args = super::ballista_fixture::rpcs(out, entity, name).pop().expect(rpc);
    let float = |i: usize| f32::from_le_bytes(args[i..i + 4].try_into().unwrap());
    (float(at[0]), float(at[1]))
}

fn message(r: &Rider) -> rsf_proto::generated::protobuf::Entity {
    let w = r.h.sim.world();
    let t = w.resource::<SimTime>();
    save(w, r.horse, SaveInfo { for_disk: false, ..SaveInfo::disk(t.seconds(), t.frame) }).unwrap()
}

fn rolls(wheels: f32, speed: f32) -> bool {
    speed > 2.0 && (2.5..4.0).contains(&(wheels / speed))
}

/// Straight on, then to the right.
pub(super) fn ride(prefab: &str, rpc: &str) -> Rider {
    let mut r = Rider::on(prefab);
    crate::vehicle::engine::add_fuel(r.h.sim.world_mut(), r.horse, 100);
    r.hold(FORWARD, 64);
    // off the throttle: a driven wheel spins at its top speed while it is off the ground
    let out = r.hold(0, 8);
    let ((straight, wheels), speed) = (sent(&r, &out, rpc, [4, 9]), r.speed());
    println!("speed {speed:.2} m/s, sent steer {straight:.2} wheels {wheels:.2}");
    assert!(straight == 0.0 && rolls(wheels, speed), "sent steer {straight}, wheels {wheels} at {speed} m/s");

    let out = r.hold(FORWARD | RIGHT, 12);
    let steer = sent(&r, &out, rpc, [4, 9]).0;
    let b = message(&r).bike.unwrap();
    println!("speed {:.2} m/s, sent steer {steer:.2}, message {} {}", r.speed(), b.steer_input, b.drive_wheel_vel);
    assert!(steer > 1.0 && b.steer_input > 1.0 && b.drive_wheel_vel > 10.0, "sent steer {steer}, message {b:?}");
    r
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_motorbike_sends_its_steer_angle_and_wheel_speed() {
    let _lock = one_scene();
    let mut r = ride(MOTORBIKE, "BikeUpdate");
    // a burnout, throttle and handbrake at a stand, adds 20
    r.hold(BACKWARD, 40);
    r.hold(DUCK, 24);
    let out = r.hold(FORWARD | DUCK, 8);
    let wheels = sent(&r, &out, "BikeUpdate", [4, 9]).1;
    println!("speed {:.2} m/s, sent wheels {wheels:.2} in a burnout", r.speed());
    assert!(wheels > 19.0, "no burnout: {wheels}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pedal_bike_sends_its_steer_angle_and_wheel_speed() {
    let _lock = one_scene();
    ride(PEDAL_BIKE, "BikeUpdateSP");
}

/// `Bike.DoBunnyHop`: at least 2.5 m/s up, once in three seconds.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pedal_bike_hops_on_the_second_button() {
    let _lock = one_scene();
    let mut r = Rider::on(PEDAL_BIKE);
    r.hold(0, 32);
    let highest = |r: &mut Rider, buttons: i32| {
        let from = r.at().position.y;
        r.hold(buttons, 1);
        let hops = r.has(crate::base::flags::RESERVED10);
        let top = (0..12).fold(from, |top, _| {
            r.hold(0, 1);
            top.max(r.at().position.y)
        });
        (top - from, hops)
    };
    let (up, hops) = highest(&mut r, FIRE_SECONDARY);
    println!("hop: {up:.3} m");
    assert!(hops && up > 0.15, "{up} m, hopping {hops}");
    assert!(!r.has(crate::base::flags::RESERVED10), "down again");
    let (up, hops) = highest(&mut r, FIRE_SECONDARY);
    assert!(!hops && up < 0.05, "a second hop after 0.8 s: {up} m");
    r.hold(0, 40);
    assert!(highest(&mut r, FIRE_SECONDARY).1, "no hop after three seconds");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_car_sends_its_steer_angle_and_wheel_speed() {
    let _lock = one_scene();
    let mut r = Rider::on(CAR);
    let q = crate::entity::bounds::rotation_of(r.h.sim.world(), r.horse);
    let v = q.rotate(rsf_physics::v3(0.0, 0.0, 8.0));
    crate::item_physics::physx::cars::with_car(r.h.sim.world_mut(), r.horse, |px, c| px.set_velocity(c.id, [v.x, v.y, v.z], [0.0; 3])).expect("not in the scene");
    let out = r.hold(RIGHT, 12);
    let c = message(&r).modular_car.unwrap();
    let (steer, wheels) = sent(&r, &out, "ModularCarUpdate", [0, 5]);
    let speed = r.speed();
    println!("speed {speed:.2} m/s, sent steer {steer:.2} wheels {wheels:.2}");
    assert!(steer > 1.0 && rolls(wheels, speed), "sent steer {steer}, wheels {wheels} at {speed} m/s");
    assert!(c.steer_angle > 1.0 && rolls(c.drive_wheel_vel, speed), "message {c:?}");
}
