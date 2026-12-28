//! A finished boat back in edit mode through its station's `EditBoat`, and who may not.

use super::boat_block::{BOAT, PRIVILEGE, call};
use super::boat_drive::{Finished, finished};
use super::boat_wheel::become_user;
use crate::base::flags::ON;
use crate::combat::health_port::{get_health, set_health};
use crate::deployable::ctx;
use crate::entity::player::Player;
use crate::entity::saved::Restored;

#[test]
fn a_finished_boat_is_edited_again() {
    let Finished { mut b, station, boat, hull, wheel, sail } = finished();
    let w = b.h.sim.world_mut();
    let before = crate::entity::bounds::position(w, hull).unwrap();
    // two hits the boat took: 20 through the hull, 10 through a deployable
    set_health(w, boat, 45.0);
    let record = rsf_proto::generated::protobuf::BoatBuildingBlock { damage_taken: 20.0 };
    w.get_mut::<Restored>(hull).unwrap().0.boat_building_block = Some(Box::new(record));
    call(&mut b, station, "BoatBuildingStation.EditBoat");

    let w = b.h.sim.world();
    assert!(ctx::has(w, station, ON), "in edit mode");
    assert!(b.spawned(BOAT).is_empty());
    for part in [hull, wheel, sail] {
        assert!(w.get_entity(part).is_ok());
        assert_eq!(crate::children::parent_of(w, part), None);
    }
    assert!((crate::entity::bounds::position(w, hull).unwrap() - before).length() < 1e-3);
    // PlayerBoat.cs:839-872: 75 - 20; the boat's 45 are less than that, so nothing is given back, and nothing more taken
    assert_eq!(get_health(w, hull), 55.0, "its own damageTaken only");
    assert_eq!(w.get::<crate::building::Placed>(station).unwrap().boat.cached_wheel, Some(wheel));

    // the wheel is the station's again, so its list decides who finishes
    let player = b.player();
    let me = b.h.sim.world().get::<Player>(player).unwrap().userid;
    let privilege = b.spawned(PRIVILEGE)[0].1;
    crate::privilege::vehicle_privilege::add_player(b.h.sim.world_mut(), privilege, me);
    call(&mut b, station, "BoatBuildingStation.FinishBuilding");
    assert_eq!(b.spawned(BOAT).len(), 1, "and finished once more");
}

#[test]
fn a_locked_boat_is_not_edited_by_a_stranger() {
    let Finished { mut b, station, wheel, .. } = finished();
    let player = b.player();
    crate::deployable::boat_lock::try_add_a_lock(b.h.sim.world_mut(), wheel, "1234", player);
    become_user(&mut b, 8);
    call(&mut b, station, "BoatBuildingStation.EditBoat");
    assert!(!ctx::has(b.h.sim.world(), station, ON));
    assert_eq!(b.spawned(BOAT).len(), 1);
}

#[test]
fn a_boat_that_drifted_half_out_is_not_edited() {
    let Finished { mut b, station, boat, .. } = finished();
    let w = b.h.sim.world_mut();
    w.get_mut::<crate::entity::Transform>(boat).unwrap().position.x += 9.0;
    call(&mut b, station, "BoatBuildingStation.EditBoat");
    assert!(!ctx::has(b.h.sim.world(), station, ON));
    assert_eq!(b.spawned(BOAT).len(), 1);
}
