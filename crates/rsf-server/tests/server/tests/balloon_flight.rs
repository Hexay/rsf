//! A player flies a hot air balloon: fuel and `EngineSwitch` by RPC from inside the basket, then ticks alone.

use super::boat_afloat::{Skipper, flat, standing};
use super::harness::Harness;
use super::physx_player_boat::{boot, one_scene};
use crate::math::Vec3;

const BALLOON: &str = "assets/prefabs/deployable/hot air balloon/hotairballoon.prefab";

fn aboard() -> Skipper {
    let lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    let at = super::physx_heli::flat(w);
    let id = w.resource::<crate::truth::Prefabs>().id_of(BALLOON).expect(BALLOON);
    let balloon = crate::entity::spawn::create_entity(w, id, at, Vec3::ZERO).unwrap();
    let mut s = standing(Harness::from_sim(sim), balloon, Vec3::new(at.x + 2.5, at.y, at.z), 0.0, lock);
    s.hold(0, 32);
    let at = s.at();
    s.goes(Vec3::new(at.x, at.y + 0.3, at.z));
    s.hold(0, 32);
    s
}

/// The height of `s`'s eyes' owner in the world.
fn rider(s: &Skipper) -> Vec3 {
    crate::entity::bounds::world_frame(s.h.sim.world(), s.player).0.into()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn a_fuelled_balloon_rises_drifts_and_comes_down_with_its_rider() {
    let mut s = aboard();
    s.refuel(100);
    let ground = s.at();
    s.call("EngineSwitch", vec![1]);
    s.hold(0, 8 * 16);
    let inflating = s.at();
    // 10 s to inflate, 4 to lift off, then about 2 m/s
    s.hold(0, 32 * 16);
    let (up, aboard) = (s.at(), rider(&s));
    // `ScheduleOff` 60 s after the switch
    s.hold(0, 22 * 16);
    let on = s.on();
    s.hold(0, 60 * 16);
    let landed = s.at();
    println!("measured balloon: ground {ground:?}, 8 s {inflating:?}, 40 s {up:?} with its rider at {aboard:?}, 122 s {landed:?}");
    assert!((inflating.y - ground.y).abs() < 0.3, "left the ground half inflated");
    assert!(up.y - ground.y > 30.0, "rose {} m", up.y - ground.y);
    assert!(flat(ground, up) > 5.0, "no wind");
    assert!(flat(up, aboard) < 2.0 && (0.0..3.0).contains(&(aboard.y - up.y)), "its rider stayed behind");
    assert!(!on, "still burning after 62 s");
    let terrain = s.h.sim.world().resource::<crate::world::WorldInfo>().height.height(landed.x, landed.z);
    assert!(landed.y - terrain.max(0.0) < 15.0, "still up at {}", landed.y);
}
