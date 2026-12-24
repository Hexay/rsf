//! `rsf.pins` `mounts`: a rider's `RPC_WantsMount` on another seat (vehicle::pins::outcome).

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Payload, RpcMessage};

use super::ballista_fixture::*;
use super::damage_fixture::player;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::vehicle::Mounted;

/// The rider of one gun with a dismount and a mount pinned, and another gun beside it.
struct Rider {
    b: Bal,
    own: Entity,
    other: Entity,
}

impl Rider {
    /// `asked`: the mount pin's `changes_seat`.
    fn new(asked: Option<f64>) -> Self {
        let mut b = Bal::new();
        let w = b.h.sim.world_mut();
        let at = Vec3::new(b.at.x + 2.0, b.at.y, b.at.z);
        let other = crate::entity::spawn::create_prefab(w, STATIC_GUN, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::lifecycle::server_init(w, other);
        crate::entity::network::send_network_update_immediate(w, other);
        b.mount();
        assert!(b.mounted());

        let (p, w) = (player(&b.h, 1), b.h.sim.world_mut());
        let own = w.get::<Mounted>(p).unwrap().seat;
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
        Self { b, own, other }
    }

    fn ask(&mut self, seat: Entity) {
        let entity = self.b.h.sim.world().get::<Networkable>(seat).unwrap().id.0;
        let msg = RpcMessage { entity, name_id: crate::vehicle::mount::RPC_WANTS_MOUNT, args: vec![] };
        self.b.h.send(1, msg.encode().unwrap());
    }

    /// Asks for the other gun; whether it sits there and how many mount pins are left.
    fn ask_for_other(&mut self) -> (bool, usize) {
        self.ask(self.other);
        let (p, w) = (player(&self.b.h, 1), self.b.h.sim.world());
        (w.get::<Mounted>(p).is_some_and(|m| m.seat == self.other), w.resource::<SpawnPins>().vehicles.mounts["7"].len())
    }
}

/// `MountPlayer`'s `EnsureDismounted`: vanilla's dismount and mount come from the one request (clocks-s5 74.13 s).
#[test]
fn a_rider_changes_seats_on_one_recorded_request() {
    assert_eq!(Rider::new(Some(0.0)).ask_for_other(), (true, 0));
}

#[test]
fn a_request_vanilla_refused_changes_no_seat() {
    assert_eq!(Rider::new(None).ask_for_other(), (false, 2), "the mount came from another request");
    assert_eq!(Rider::new(Some(0.09)).ask_for_other(), (false, 2), "the mount's request is still ahead");
}

#[test]
fn a_later_request_takes_no_waiting_seat_change() {
    let mut r = Rider::new(Some(0.0));
    r.ask(r.own);
    assert_eq!(r.ask_for_other(), (false, 2), "the recorded request was handled");

    let mut r = Rider::new(Some(0.0));
    r.b.h.advance(Duration::from_millis(60));
    assert_eq!(r.ask_for_other(), (false, 2), "the recorded request never came");
}
