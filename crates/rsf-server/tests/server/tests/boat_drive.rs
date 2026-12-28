//! A finished boat's wheel through its RPCs: taking it and leaving it.

use std::time::Duration;

use bevy_ecs::prelude::Entity;

use super::boat_block::{BOAT, HULL, SAIL, SPOT, WHEEL, call, deploy, lab, place};
use super::building_harness::*;
use crate::base::flags::{BUSY, IN_USE, RESERVED17};
use crate::deployable::ctx;
use crate::vehicle::mount::{RPC_WANTS_DISMOUNT, RPC_WANTS_MOUNT, mounted_on};

pub(super) struct Finished {
    pub b: Builder,
    pub station: Entity,
    pub boat: Entity,
    pub hull: Entity,
    pub wheel: Entity,
    pub sail: Entity,
}

pub(super) fn finished() -> Finished {
    let (mut b, station) = lab(true);
    place(&mut b, SPOT);
    let hull = b.spawned(HULL)[0].1;
    let wheel = deploy(&mut b, WHEEL, -0.5, 90.0);
    let sail = deploy(&mut b, SAIL, 0.5, 0.0);
    call(&mut b, station, "BoatBuildingStation.FinishBuilding");
    let boat = b.spawned(BOAT)[0].1;
    Finished { b, station, boat, hull, wheel, sail }
}

fn rpc(b: &mut Builder, e: Entity, name_id: u32) {
    let entity = ctx::net_id(b.h.sim.world(), e);
    let m = rsf_net::RpcMessage { entity, name_id, args: vec![] };
    b.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    b.h.advance(Duration::from_millis(200));
}

#[test]
fn a_player_takes_and_leaves_the_wheel_of_a_finished_boat() {
    let Finished { mut b, boat, wheel, .. } = finished();
    let player = b.player();
    rpc(&mut b, wheel, RPC_WANTS_MOUNT);
    let w = b.h.sim.world();
    assert_eq!(mounted_on(w, wheel), Some(player));
    assert!(ctx::has(w, wheel, BUSY));
    // accept-boats-v4, AttemptMount r1#136110: the boat's flags after it
    assert_eq!(ctx::flags(w, boat) & (IN_USE | RESERVED17), RESERVED17);

    rpc(&mut b, wheel, RPC_WANTS_DISMOUNT);
    let w = b.h.sim.world();
    assert_eq!(mounted_on(w, wheel), None);
    assert!(!ctx::has(w, wheel, BUSY));
    assert!(!ctx::has(w, boat, RESERVED17));
}
