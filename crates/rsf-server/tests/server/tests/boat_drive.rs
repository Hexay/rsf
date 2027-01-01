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

pub(super) fn rpc(b: &mut Builder, e: Entity, name_id: u32) {
    let entity = ctx::net_id(b.h.sim.world(), e);
    let m = rsf_net::RpcMessage { entity, name_id, args: vec![] };
    b.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    b.h.advance(Duration::from_millis(200));
}

/// BaseMountable.cs:804-818: triggers first, then the client is told. accept-boats-v4 #83 has the offset under the boat.
#[test]
fn a_rider_let_off_inside_a_parent_trigger_is_told_its_place_under_the_parent() {
    use crate::entity::antihack::{FORCE_POSITION_TO, FORCE_POSITION_TO_PARENT_OFFSET};
    let Finished { mut b, boat, wheel, .. } = finished();
    let player = b.player();
    rpc(&mut b, wheel, RPC_WANTS_MOUNT);
    let w = b.h.sim.world_mut();
    assert_eq!(mounted_on(w, wheel), Some(player));
    assert!(crate::parent::of(w, player).is_none());
    let deck = super::train_platform::trigger("TriggerParent", "deck", [0.0, 6.0, 0.0], [12.0, 12.0, 12.0]);
    let own = crate::truth::parent_triggers::parse(&deck).unwrap();
    // Gotcha: contents go by index; the seated player is in the hull's own trigger 0
    crate::parent::trigger::remove_from_triggers(w, player);
    w.get_mut::<crate::vehicle::Vehicle>(boat).unwrap().block_triggers = vec![own];

    let w = b.h.sim.world();
    let m =rsf_net::RpcMessage { entity: ctx::net_id(w, wheel), name_id: RPC_WANTS_DISMOUNT, args: vec![] };
    let ps = super::harness::packets(&b.h.send(1, rsf_net::Payload::encode(&m).unwrap()), 1);
    let w = b.h.sim.world();
    assert_eq!(mounted_on(w, wheel), None);
    assert_eq!(crate::parent::of(w, player).map(|p| p.entity), Some(boat));
    let sent = |id: u32| ps.iter().filter(|p| matches!(p, rsf_net::Packet::RpcMessage(r) if r.name_id == id)).count();
    assert_eq!((sent(FORCE_POSITION_TO), sent(FORCE_POSITION_TO_PARENT_OFFSET)), (0, 1));
}

/// SteeringWheel.CheckSeatClipping: a boat that drives its rider's head into something lets go of them.
#[test]
fn a_rider_whose_head_ends_up_in_a_wall_leaves_the_wheel() {
    let Finished { mut b, wheel, .. } = finished();
    rpc(&mut b, wheel, RPC_WANTS_MOUNT);
    b.h.advance(Duration::from_secs(1));
    let w = b.h.sim.world_mut();
    assert_eq!(mounted_on(w, wheel), Some(b.player()));
    let w = b.h.sim.world_mut();
    let (at, rot) = crate::entity::bounds::world_frame(w, wheel);
    let eye = ctx::prefab(w, wheel).and_then(|p| p.components.mount.as_ref()?.eye).unwrap().0;
    let geom = rsf_physics::Geom::Sphere { center: at + rot.rotate(eye), radius: 0.1 };
    let wall = rsf_physics::Collider { geom, layer: 0, owner: 0, px: None };
    w.resource_mut::<crate::physics::Physics>().world.add_dynamic(wall);
    b.h.advance(Duration::from_millis(200));
    assert_eq!(mounted_on(b.h.sim.world(), wheel), None);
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
