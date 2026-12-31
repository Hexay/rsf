//! `BaseHelicopter.ProcessCollision`: a minicopter falling to the ground beside a player loses health and plays its effect.

use std::time::Duration;

use rsf_net::Packet;

use super::harness::{A_ID, Harness, packets, tick_with};
use super::physx_heli::flat;
use super::physx_player_boat::{boot, one_scene};
use crate::combat::state::health;
use crate::entity::Transform;
use crate::math::Vec3;

const MINICOPTER: &str = "assets/content/vehicles/minicopter/minicopter.entity.prefab";
const CRASH: &str = "assets/content/vehicles/minicopter/debris_effect.prefab";
const WHEEL: &str = "assets/content/vehicles/minicopter/effects/minicopter-wheel-impact.prefab";
const TICK: Duration = Duration::from_micros(62_500);

/// (health lost, crash effects and wheel bumps the player got) of a minicopter let go `drop` metres up, after 6 s.
fn fall(drop: f32, pinned: bool) -> (f32, usize, usize) {
    let mut sim = boot();
    let w = sim.world_mut();
    if pinned {
        w.init_resource::<crate::populate::pinned::Delayed>();
    }
    w.resource_mut::<crate::config::ServerConfig>().physx_rides = true;
    let at = flat(w);
    let id = w.resource::<crate::truth::Prefabs>().id_of(MINICOPTER).expect(MINICOPTER);
    let mut h = Harness::from_sim(sim);
    h.join(1, A_ID);
    let beside = Vec3::new(at.x - 10.0, at.y + 0.1, at.z);
    let w = h.sim.world_mut();
    let player = w.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
    w.get_mut::<Transform>(player).unwrap().position = beside;
    let (mut stream, _) = h.wake(1, beside);
    let heli = crate::entity::spawn::create_entity(h.sim.world_mut(), id, Vec3::new(at.x, at.y + drop, at.z), Vec3::ZERO).unwrap();
    let full = health(h.sim.world(), heli);
    let mut out = Vec::new();
    for _ in 0..96 {
        h.send(1, tick_with(&mut stream, beside, Vec3::ZERO, 0));
        out.extend(h.advance(TICK));
    }
    let played = |path: &str| {
        let fx = h.sim.world().resource::<crate::truth::StringPool>().get(path);
        packets(&out, 1).iter().filter(|p| matches!(p, Packet::Effect(e) if e.0.pooledstringid == fx)).count()
    };
    let (crashes, bumps) = (played(CRASH), played(WHEEL));
    let lost = full - h.sim.world().get_entity(heli).map_or(0.0, |_| health(h.sim.world(), heli));
    println!("climb: fell {drop} m: lost {lost:.1} of {full}, {crashes} crash effects, {bumps} wheel bumps");
    (lost, crashes, bumps)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_falling_minicopter_is_damaged_where_a_set_down_one_is_not() {
    let _lock = one_scene();
    let (lost, crashes, _) = fall(0.5, false);
    assert_eq!((lost, crashes), (0.0, 0));
    let (lost, crashes, _) = fall(12.0, false);
    assert!(lost > 50.0 && crashes > 0, "lost {lost}, {crashes} effects");
}

/// Vanilla's minicopter spawned 0.34 m up bumps once per wheel (rides-v1).
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn each_wheel_bumps_once_as_a_minicopter_is_set_down() {
    let _lock = one_scene();
    assert_eq!(fall(0.34, false).2, 3);
}

/// A replay plays the recorded bumps (`vehicle_collisions`), not ours as well.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_replays_wheel_bumps_are_its_pins() {
    let _lock = one_scene();
    assert_eq!(fall(0.34, true).2, 0);
}
