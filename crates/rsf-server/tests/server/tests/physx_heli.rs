//! A player at the controls of a minicopter: mount RPC, FORWARD held in the ticks, engine start, lift-off.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::harness::{A_ID, Harness, tick_with};
use super::physx_player_boat::{boot, one_scene};
use crate::entity::Transform;
use crate::math::Vec3;
use crate::vehicle::mount::{RPC_WANTS_MOUNT, mounted_on};

const FORWARD: i32 = rsf_vehicle::input::button::FORWARD;
const MINICOPTER: &str = "assets/content/vehicles/minicopter/minicopter.entity.prefab";
const SCRAP_HELI: &str = "assets/content/vehicles/scrap heli carrier/scraptransporthelicopter.prefab";
const ATTACK_HELI: &str = "assets/content/vehicles/attackhelicopter/attackhelicopter.entity.prefab";
const TICK: Duration = Duration::from_micros(62_500);

/// The flattest dry 12 m square of a coarse grid.
pub fn flat(w: &World) -> Vec3 {
    let height = &w.resource::<crate::world::WorldInfo>().height;
    let spread = |x: f32, z: f32| {
        let around = [(0.0, 0.0), (6.0, 6.0), (-6.0, 6.0), (6.0, -6.0), (-6.0, -6.0)].map(|(a, b)| height.height(x + a, z + b));
        let low = around.iter().copied().fold(f32::MAX, f32::min);
        (low, around.iter().copied().fold(f32::MIN, f32::max) - low)
    };
    let steps = || (-40..=40i16).map(|i| f32::from(i) * 10.0);
    let spots = steps().flat_map(|x| steps().map(move |z| (x, z)));
    let physics = &w.resource::<crate::physics::Physics>().world;
    // nothing but terrain within 12 m, from 80 m up
    let clear = |x: f32, z: f32| {
        let steps = || (-6..=6i16).map(|i| f32::from(i) * 2.0);
        steps().flat_map(|a| steps().map(move |b| (x + a, z + b))).all(|(x, z)| {
            let y = height.height(x, z);
            let hit = physics.raycast(rsf_physics::v3(x, y + 80.0, z), rsf_physics::v3(0.0, -1.0, 0.0), 90.0, &rsf_physics::QueryFilter::default());
            hit.is_some_and(|h| (h.point.y - y).abs() < 0.2)
        })
    };
    let dry = spots.map(|(x, z)| (x, z, spread(x, z))).filter(|s| s.2.0 > 5.0 && s.2.1 < 1.0 && clear(s.0, s.1));
    let (x, z, _) = dry.min_by(|a, b| a.2.1.total_cmp(&b.2.1)).unwrap();
    Vec3::new(x, height.height(x, z), z)
}

/// Metres `path` rose above its start: greatest over 12 s of FORWARD.
fn climb(path: &str, rides: bool) -> f32 {
    let mut sim = boot();
    let w = sim.world_mut();
    w.resource_mut::<crate::config::ServerConfig>().physx_rides = rides;
    let at = flat(w);
    let id = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
    let heli = crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y + 0.5, at.z), Vec3::ZERO).unwrap();
    let mut h = Harness::from_sim(sim);
    h.join(1, A_ID);
    let beside = Vec3::new(at.x - 2.0, at.y + 0.1, at.z);
    let w = h.sim.world_mut();
    let player = w.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
    w.get_mut::<Transform>(player).unwrap().position = beside;
    let (mut stream, _) = h.wake(1, beside);
    crate::vehicle::engine::add_fuel(h.sim.world_mut(), heli, 100).expect("a tank");
    for _ in 0..32 {
        h.send(1, tick_with(&mut stream, beside, Vec3::ZERO, 0));
        h.advance(TICK);
    }
    let seats = crate::vehicle::seats_of(h.sim.world_mut(), heli);
    let [pilot, next] = [0, 1].map(|i| crate::entity::bounds::world_frame(h.sim.world(), seats[i]).0);
    let mut out = rsf_unity::arr::normalized([pilot.x - next.x, 0.0, pilot.z - next.z]);
    if path == ATTACK_HELI {
        // the engine is behind the pilot
        out[0] -= 1.2;
    }
    let beside = Vec3::new(pilot.x + out[0], pilot.y + 0.1, pilot.z + out[2]);
    h.sim.world_mut().get_mut::<Transform>(player).unwrap().position = beside;
    let entity = crate::deployable::ctx::net_id(h.sim.world(), heli);
    let mount = rsf_net::RpcMessage { entity, name_id: RPC_WANTS_MOUNT, args: vec![] };
    h.send(1, rsf_net::Payload::encode(&mount).unwrap());
    let riders: Vec<_> = seats.iter().map(|&s| mounted_on(h.sim.world(), s)).collect();
    assert_eq!(riders[0], Some(player), "not at the controls: {riders:?}, pilot {pilot:?}, next {next:?}");
    let start = h.sim.world().get::<Transform>(heli).unwrap().position.y;
    let mut top = f32::MIN;
    for _ in 0..192 {
        h.send(1, tick_with(&mut stream, beside, Vec3::ZERO, FORWARD));
        h.advance(TICK);
        top = top.max(h.sim.world().get::<Transform>(heli).unwrap().position.y);
    }
    assert!(crate::deployable::ctx::has(h.sim.world(), heli, crate::base::flags::ON), "engine off");
    let left = fuel(h.sim.world_mut(), heli);
    println!("climb {path} rides {rides}: {:.2} m, fuel left {left}", top - start);
    assert!(left < 100, "no fuel burnt");
    top - start
}

fn fuel(w: &mut World, heli: Entity) -> i32 {
    let tank = crate::vehicle::loot::fuel_storage(w, heli).expect("a tank");
    w.get::<crate::loot::LootInventory>(tank).unwrap().0.items.iter().map(|i| i.amount).sum()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pilot_lifts_an_attack_helicopter_off() {
    let _lock = one_scene();
    assert!(climb(ATTACK_HELI, true) > 5.0);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pilot_lifts_a_minicopter_off_only_as_a_physx_body() {
    let _lock = one_scene();
    assert!(climb(MINICOPTER, false).abs() < 0.01);
    assert!(climb(MINICOPTER, true) > 5.0);
}

/// Metres over the ground a landed `path` moves in 10 s, 2 s after it was set down.
fn parked_slide(path: &str) -> f32 {
    let mut sim = boot();
    let w = sim.world_mut();
    w.resource_mut::<crate::config::ServerConfig>().physx_rides = true;
    let at = flat(w);
    let id = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
    let heli = crate::entity::spawn::create_entity(w, id, Vec3::new(at.x, at.y + 0.5, at.z), Vec3::ZERO).unwrap();
    let mut h = Harness::from_sim(sim);
    let mut wait = |s: u32| {
        for _ in 0..16 * s {
            h.advance(TICK);
        }
        h.sim.world().get::<Transform>(heli).unwrap().position
    };
    let (a, b) = (wait(2), wait(10));
    let slid = (b.x - a.x).hypot(b.z - a.z);
    println!("climb: parked {path} slid {slid:.4} m");
    slid
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_parked_helicopter_stands_still() {
    let _lock = one_scene();
    let slid = [MINICOPTER, SCRAP_HELI].map(parked_slide);
    assert!(slid.iter().all(|&s| s < 0.02), "{slid:?}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_pilot_lifts_a_scrap_helicopter_off() {
    let _lock = one_scene();
    assert!(climb(SCRAP_HELI, true) > 5.0);
}
