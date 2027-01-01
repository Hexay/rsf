//! A player lets a ship's escape boat go (`RHIB.Server_Release`).

use super::boat_afloat::{Skipper, standing};
use super::harness::Harness;
use crate::entity::bounds::{parent_entity, position, world_frame};
use crate::math::Vec3;

const SHIP: &str = "assets/content/vehicles/boats/cargoship/cargoshiptest.prefab";

/// A player beside the driver's seat of the escape boat of a ship off the map.
fn on_the_ship() -> Skipper {
    let lock = super::physx_player_boat::one_scene();
    let mut sim = super::player_water::boot_with(|c| {
        c.physx = true;
        c.determ.start_follows = true;
    });
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(SHIP).unwrap();
    let ship = crate::entity::spawn::create_entity(w, prefab, Vec3::new(-900.0, 0.0, 0.0), Vec3::ZERO).unwrap();
    let boat = crate::children::children_of(w, ship).into_iter().find(|&c| crate::deployable::ctx::is(w, c, "RHIB")).expect("no escape boat");
    let seat = crate::vehicle::seats_of(w, boat).into_iter().find(|&s| crate::vehicle::is_driver_seat(w, boat, s)).unwrap();
    let p = world_frame(w, seat).0;
    standing(Harness::from_sim(sim), boat, Vec3::new(p.x, p.y, p.z - 1.0), 0.0, lock)
}

fn lowered(s: &Skipper) -> bool {
    s.h.sim.world().get::<crate::vehicle::engine::Engine>(s.boat).unwrap().0.boat.com_lowered
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_released_escape_boat_falls_into_the_sea() {
    let mut s = on_the_ship();
    let hung = |s: &Skipper| parent_entity(s.h.sim.world(), s.boat).is_some();
    let near = position(s.h.sim.world(), s.player).unwrap();
    // gotcha: to the side, not above: a level look ignores height (`OBB.Trace` of a ray square to an axis)
    s.goes(Vec3::new(near.x + 30.0, near.y, near.z));
    s.call("Server_Release", vec![]);
    assert!(hung(&s), "released from 30 m away");
    let high = world_frame(s.h.sim.world(), s.boat).0;
    s.goes(Vec3::new(near.x, near.y, near.z));
    s.call("Server_Release", vec![]);
    assert!(!hung(&s), "still on the ship");
    assert!(lowered(&s));
    s.hold(0, 40);
    assert!(lowered(&s), "2.5 s later");
    s.hold(0, 16);
    assert!(!lowered(&s), "3.5 s later");
    s.hold(0, 96);
    let at = world_frame(s.h.sim.world(), s.boat);
    let up = crate::math::unity::rotate(at.1, rsf_physics::Vec3::UP);
    println!("measured escape boat: from {} m to {} m, up {}", high.y, at.0.y, up.y);
    assert!(at.0.y < high.y - 3.0 && at.0.y > -2.0, "{} m, from {} m", at.0.y, high.y);
    assert!(up.y > 0.7, "on its side: {}", up.y);
}
