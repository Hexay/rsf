//! A finished boat on `boat_block`'s station: what FinishBuilding makes of a hull with its deployables, and its demolition.

use super::boat_block::{BOAT, HULL, SAIL, SPOT, WHEEL, call, deploy, lab, place};
use crate::base::flags::{BUSY, ON, RESERVED3, RESERVED13};
use crate::deployable::ctx;

#[test]
fn a_hull_with_wheel_and_sail_becomes_a_boat() {
    let (mut b, station) = lab(true);
    place(&mut b, SPOT);
    let hull = b.spawned(HULL)[0].1;
    let wheel = deploy(&mut b, WHEEL, -0.5, 90.0);
    let sail = deploy(&mut b, SAIL, 0.5, 0.0);
    ctx::set(b.h.sim.world_mut(), sail, RESERVED3, true);
    let before = crate::entity::bounds::position(b.h.sim.world(), hull).unwrap();
    call(&mut b, station, "BoatBuildingStation.FinishBuilding");

    let boats = b.spawned(BOAT);
    let w = b.h.sim.world();
    assert!(!ctx::has(w, station, ON), "left edit mode");
    assert_eq!(boats.len(), 1);
    let boat = boats[0].1;
    for part in [hull, wheel, sail] {
        assert_eq!(crate::children::parent_of(w, part), Some(boat));
    }
    assert!((crate::entity::bounds::position(w, hull).unwrap() - before).length() < 1e-3, "the hull stays where it was built");
    let at = w.get::<crate::entity::Transform>(boat).unwrap();
    assert_eq!(at.position.y, 0.0, "Env.oceanlevel");
    assert!((at.rotation.y - 90.0).abs() < 1e-3, "the wheel's heading: {:?}", at.rotation);
    assert_eq!(crate::combat::health_port::get_health(w, boat), 75.0, "its blocks' health");
    let player = crate::admin::active_players(b.h.sim.world_mut())[0];
    let w = b.h.sim.world();
    assert_eq!(crate::deployable::signs::access::owner(w, boat), w.get::<crate::entity::player::Player>(player).unwrap().userid);
    let size = &w.get::<crate::entity::saved::Restored>(boat).unwrap().0.player_boat.as_deref().unwrap().size;
    for (got, want) in [(size.x, 2.8), (size.y, 8.8), (size.z, 2.8)] {
        assert!((got - want).abs() < 1e-3, "{size:?}");
    }
    let now = crate::determinism::start::time(w);
    let unused = crate::vehicle::player_boat::time_since_last_used(w, boat, now).unwrap();
    assert!(now > 6.0 && (0.0..1.0).contains(&unused), "counted from its spawn: {unused} at {now}");
    assert_eq!(ctx::flags(w, sail) & (BUSY | RESERVED3 | RESERVED13), BUSY | RESERVED3 | RESERVED13, "the sail comes up");
}

/// `BoatBuildingStation.CheckAutoClose` on a live server: every 150 +- 15 s, the second empty pass closes.
#[test]
fn an_empty_station_closes_once_its_players_are_gone() {
    /// Whether the station still edits after 400 s, with a hull on it, its player far off or both.
    fn edits(hull: bool, away: bool) -> bool {
        let (mut b, station) = lab(true);
        crate::determinism::start::install_free(b.h.sim.world_mut());
        let player = b.player();
        let home = b.h.sim.world().get::<crate::entity::Transform>(player).unwrap().position;
        call(&mut b, station, "BoatBuildingStation.FinishBuilding");
        super::boat_edit::edit(&mut b, station);
        assert!(ctx::has(b.h.sim.world(), station, ON));
        if hull {
            crate::entity::antihack::teleport(b.h.sim.world_mut(), player, home);
            place(&mut b, SPOT);
            assert_eq!(b.spawned(HULL).len(), 1);
        }
        if away {
            crate::entity::antihack::teleport(b.h.sim.world_mut(), player, crate::math::Vec3::new(300.0, 5.0, 300.0));
        }
        for _ in 0..800 {
            b.h.advance(std::time::Duration::from_millis(500));
        }
        ctx::has(b.h.sim.world(), station, ON)
    }
    assert!(!edits(false, true));
    assert!(edits(false, false), "a player stands within 40 m");
    assert!(edits(true, true), "a hull is left on it");
}

#[test]
fn a_boat_block_is_demolished_by_its_owner_without_a_cupboard() {
    /// Whether a hull at `SPOT` past its demolish window goes, on a finished boat or not.
    fn demolished(owned: bool, finished: bool) -> bool {
        let (mut b, station) = lab(true);
        place(&mut b, SPOT);
        let hull = b.spawned(HULL)[0].1;
        if finished {
            deploy(&mut b, WHEEL, -0.5, 90.0);
            deploy(&mut b, SAIL, 0.5, 0.0);
            call(&mut b, station, "BoatBuildingStation.FinishBuilding");
            assert_eq!(b.spawned(BOAT).len(), 1);
        }
        let mut placed = b.h.sim.world_mut().get_mut::<crate::building::Placed>(hull).unwrap();
        placed.flags = 0;
        if !owned {
            placed.owner = 1;
        }
        let entity = ctx::net_id(b.h.sim.world(), hull);
        let rpc = rsf_net::RpcMessage { entity, name_id: crate::building::demolish::DO_DEMOLISH, args: vec![] };
        b.h.send(1, rsf_net::Payload::encode(&rpc).unwrap());
        b.h.advance(std::time::Duration::from_millis(200));
        b.spawned(HULL).is_empty()
    }
    assert!(demolished(true, false));
    assert!(!demolished(false, false), "a stranger's");
    assert!(!demolished(true, true), "part of a finished boat");
}
