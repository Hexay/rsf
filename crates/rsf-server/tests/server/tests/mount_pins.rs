//! `rsf.pins` `mounts`: a rider's `RPC_WantsMount` on another seat (vehicle::pins::outcome).

use rsf_net::{Payload, RpcMessage};

use super::ballista_fixture::*;
use super::damage_fixture::player;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::vehicle::Mounted;

/// The rider of one gun asks for another; whether it sits there and how many mount pins are left. `asked`: the mount
/// pin's `changes_seat`.
fn ask_for_another_seat(asked: Option<f64>) -> (bool, usize) {
    let mut b = Bal::new();
    let w = b.h.sim.world_mut();
    let at = Vec3::new(b.at.x + 2.0, b.at.y, b.at.z);
    let other = crate::entity::spawn::create_prefab(w, STATIC_GUN, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, other);
    crate::entity::network::send_network_update_immediate(w, other);
    let other_id = w.get::<Networkable>(other).unwrap().id.0;
    b.mount();
    assert!(b.mounted());

    let (p, w) = (player(&b.h, 1), b.h.sim.world_mut());
    let Vec3 { x, y, z } = w.get::<Transform>(p).unwrap().position;
    let mut pins = SpawnPins::default();
    pins.vehicles.mounts = serde_json::from_value(serde_json::json!({ "7": [
        { "t": 0.1, "mounted": false, "pos": [x, y, z] },
        { "t": 0.1006, "mounted": true, "pos": [x + 2.0, y, z], "changes_seat": asked },
    ] }))
    .unwrap();
    w.insert_resource(pins);
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);

    let msg = RpcMessage { entity: other_id, name_id: crate::vehicle::mount::RPC_WANTS_MOUNT, args: vec![] };
    b.h.send(1, msg.encode().unwrap());
    let w = b.h.sim.world();
    (w.get::<Mounted>(p).is_some_and(|m| m.seat == other), w.resource::<SpawnPins>().vehicles.mounts["7"].len())
}

/// `MountPlayer`'s `EnsureDismounted`: vanilla's dismount and mount come from the one request (clocks-s5 74.13 s).
#[test]
fn a_rider_changes_seats_on_one_recorded_request() {
    assert_eq!(ask_for_another_seat(Some(0.0)), (true, 0));
}

#[test]
fn a_request_vanilla_refused_changes_no_seat() {
    assert_eq!(ask_for_another_seat(None), (false, 2), "the mount came from another request");
    assert_eq!(ask_for_another_seat(Some(0.09)), (false, 2), "the mount's request is still ahead");
}
