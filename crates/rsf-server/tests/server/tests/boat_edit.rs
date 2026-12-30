//! A finished boat back in edit mode through its station's `EditBoat`, and who may not.

use super::boat_block::{BOAT, PRIVILEGE, call};
use super::boat_drive::{Finished, finished, rpc};
use super::boat_wheel::become_user;
use super::building_harness::Builder;
use bevy_ecs::prelude::Entity;
use rsf_net::Packet;

use crate::base::flags::{BUSY, ON};
use crate::combat::health_port::{get_health, set_health};
use crate::deployable::ctx;
use crate::entity::antihack::FORCE_POSITION_TO;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::net::ConnId;
use crate::vehicle::mount::{RPC_WANTS_MOUNT, mounted_on};

#[test]
fn a_finished_boat_is_edited_again() {
    let Finished { mut b, station, boat, hull, wheel, sail } = finished();
    let w = b.h.sim.world_mut();
    let before = crate::entity::bounds::position(w, hull).unwrap();
    // two hits the boat took: 20 through the hull, 10 through a deployable
    set_health(w, boat, 45.0);
    let record = rsf_proto::generated::protobuf::BoatBuildingBlock { damage_taken: 20.0 };
    w.get_mut::<Restored>(hull).unwrap().0.boat_building_block = Some(Box::new(record));
    edit(&mut b, station);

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

/// accept-boats-v6, ConvertPlayerBoatToConstruction r1#81171: still in `_mounted` after OrphanChildEntities, out after the Kill.
#[test]
fn an_edit_puts_the_rider_off_the_wheel_before_the_boat_is_gone() {
    let Finished { mut b, station, boat, wheel, .. } = finished();
    let rider = b.player();
    rpc(&mut b, wheel, RPC_WANTS_MOUNT);
    assert_eq!(mounted_on(b.h.sim.world(), wheel), Some(rider));
    let gone = ctx::net_id(b.h.sim.world(), boat);

    b.h.join(2, 8);
    let w = b.h.sim.world_mut();
    let editor = w.resource::<SubscriberIndex>().0[&ConnId(2)];
    let deck = crate::entity::bounds::position(w, station).unwrap() + DECK;
    b.h.wake(2, deck.into());
    b.h.advance(std::time::Duration::from_secs(6));
    crate::entity::antihack::teleport(b.h.sim.world_mut(), editor, deck.into());
    let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == "BoatBuildingStation.EditBoat")).unwrap().0;
    let m = rsf_net::RpcMessage { entity: ctx::net_id(b.h.sim.world(), station), name_id, args: vec![] };
    let mut sent = b.h.send(2, rsf_net::Payload::encode(&m).unwrap());
    sent.extend(b.h.advance(std::time::Duration::from_millis(200)));

    let w = b.h.sim.world();
    assert!(ctx::has(w, station, ON), "in edit mode");
    assert_eq!(mounted_on(w, wheel), None, "off the wheel");
    assert!(!ctx::has(w, wheel, BUSY), "which is free again");
    let ps = super::harness::packets(&sent, 1);
    let told = ps.iter().position(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == FORCE_POSITION_TO));
    let destroyed = ps.iter().position(|p| matches!(p, Packet::EntityDestroy(d) if d.id == gone));
    assert!(told.is_some() && told < destroyed, "{told:?} {destroyed:?}");
}

#[test]
fn a_locked_boat_is_not_edited_by_a_stranger() {
    let Finished { mut b, station, wheel, .. } = finished();
    let player = b.player();
    crate::deployable::boat_lock::try_add_a_lock(b.h.sim.world_mut(), wheel, "1234", player);
    become_user(&mut b, 8);
    edit(&mut b, station);
    assert!(!ctx::has(b.h.sim.world(), station, ON));
    assert_eq!(b.spawned(BOAT).len(), 1);
}

/// On the station's deck, clear of its blocker triggers.
const DECK: rsf_physics::Vec3 = rsf_physics::v3(-1.0, 0.2, 1.4);

/// `EditBoat` from the [`DECK`].
pub(super) fn edit(b: &mut Builder, station: Entity) {
    stand(b, station, DECK);
    call(b, station, "BoatBuildingStation.EditBoat");
}

pub(super) fn ask(b: &mut Builder, target: Entity, key: &str) {
    let name_id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
    rpc(b, target, name_id);
}

#[test]
fn the_wheel_asks_the_station_for_edit_mode() {
    let Finished { mut b, station, wheel, .. } = finished();
    b.h.advance(std::time::Duration::from_secs(6));
    stand(&mut b, wheel, rsf_physics::v3(0.0, 0.8, 1.0));
    ask(&mut b, wheel, "SteeringWheel.RequestEditBoat");
    assert!(ctx::has(b.h.sim.world(), station, ON), "in edit mode");
    assert!(b.spawned(BOAT).is_empty());
}

#[test]
fn a_push_on_a_hull_pushes_its_boat() {
    let Finished { mut b, boat, hull, .. } = finished();
    let mut prefabs = b.h.sim.world_mut().resource_mut::<crate::truth::Prefabs>();
    prefabs.get_mut(BOAT).unwrap().fields.vehicle.as_mut().unwrap().has_rigid_body = true;
    let pushed = |b: &Builder| b.h.sim.world().get::<crate::vehicle::push::LastPush>(boat).is_some();
    assert!(!pushed(&b));
    ask(&mut b, hull, "BoatBuildingBlock.RPC_WantsPushParentBoat");
    assert!(pushed(&b));
}

/// The player to `at` from `e`, along the world's axes.
pub(super) fn stand(b: &mut Builder, e: Entity, at: rsf_physics::Vec3) {
    let player = b.player();
    let w = b.h.sim.world_mut();
    let to = crate::entity::bounds::position(w, e).unwrap() + at;
    crate::entity::antihack::teleport(w, player, to.into());
}

#[test]
fn nobody_may_stand_in_the_nettings_blocker_during_an_edit() {
    let Finished { mut b, station, .. } = finished();
    // accept-boats-v4, CanEnterEditMode r1#119857: the owner's place, the capsule's top in StationNettingPlayerTrigger2 (1)
    stand(&mut b, station, rsf_physics::v3(-1.0, 0.2, 0.9));
    call(&mut b, station, "BoatBuildingStation.EditBoat");
    let w = b.h.sim.world();
    assert!(!ctx::has(w, station, ON), "refused");
    assert_eq!(b.spawned(BOAT).len(), 1);

    // its box ends at z 0.7
    edit(&mut b, station);
    assert!(ctx::has(b.h.sim.world(), station, ON), "from further off");
}

#[test]
fn a_boat_that_drifted_half_out_is_not_edited() {
    let Finished { mut b, station, boat, .. } = finished();
    let w = b.h.sim.world_mut();
    w.get_mut::<crate::entity::Transform>(boat).unwrap().position.x += 9.0;
    edit(&mut b, station);
    assert!(!ctx::has(b.h.sim.world(), station, ON));
    assert_eq!(b.spawned(BOAT).len(), 1);
}
