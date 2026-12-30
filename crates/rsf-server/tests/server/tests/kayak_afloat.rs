//! A player paddling a kayak off the 1000 map: a paddle moved to the belt and drawn, the mount RPC and button ticks.

use rsf_vehicle::input::button::{LEFT, RIGHT};

use super::boat_afloat::{Skipper, alongside, flat, turned};
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::BELT;
use crate::math::Vec3;

const KAYAK: &str = "assets/content/vehicles/boats/kayak/kayak.prefab";
const PADDLE: i32 = 1_491_189_398;

/// Aboard with the paddle in hand.
fn paddler(adrift: u32) -> Skipper {
    let mut s = alongside(KAYAK, adrift);
    let uid = s.give(PADDLE, 1);
    let belt = s.h.sim.world().get::<PlayerInventory>(s.player).unwrap().containers.0[BELT].uid;
    let args = [&uid.to_le_bytes()[..], &belt.to_le_bytes(), &[0u8], &1u32.to_le_bytes(), &0i32.to_le_bytes()].concat();
    s.rpc(s.player, crate::entity::rpc_inventory::MOVE_ITEM, args);
    s.held = uid;
    s.hold(0, 8);
    s.mount();
    s
}

/// 12 s of strokes on alternate sides, then 4 s on one.
fn paddles(adrift: u32) {
    let mut s = paddler(adrift);
    let from = s.at();
    for _ in 0..12 {
        s.hold(LEFT, 9);
        s.hold(RIGHT, 9);
    }
    let ahead = flat(from, s.at());
    let yaw = s.yaw();
    s.hold(LEFT, 32);
    println!("measured {KAYAK}: adrift {adrift}, y {}, {ahead} m, turned {} deg", s.at().y, turned(yaw, s.yaw()));
    assert!(ahead > 5.0, "{ahead} m");
    assert!(turned(yaw, s.yaw()) > 5.0, "turned {}", turned(yaw, s.yaw()));
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_kayak_is_paddled() {
    paddles(16);
}

/// It sleeps first, then goes Low, which turns and so wakes its body: `BaseBoat.OnServerWake` has the Buoyancy back on a step
/// later. Vanilla's (boats-drive-v1) stayed above -1 m.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_kayak_its_paddler_leaves_does_not_sink() {
    let mut s = alongside(KAYAK, 320);
    let near = s.at();
    let to = Vec3::new(near.x - 200.0, near.y, near.z);
    // awake while the player is with it: a scene with every body asleep isn't stepped
    let w = s.h.sim.world_mut();
    let rowboat = w.resource::<crate::truth::Prefabs>().id_of(super::boat_afloat::ROWBOAT).unwrap();
    crate::entity::spawn::create_entity(w, rowboat, Vec3::new(to.x - 10.0, 0.0, to.z), Vec3::ZERO).unwrap();
    for away in 0..6 {
        s.goes(near);
        s.hold(0, 160 + 16 * away);
        s.goes(to);
        let deepest = (0..320).fold(f32::MAX, |low, _| {
            s.hold(0, 1);
            low.min(s.at().y)
        });
        println!("measured {KAYAK}: left {away}, deepest {deepest}");
        assert!(deepest > -1.5, "left {away}: {deepest}");
    }
}

/// `Kayak.LowPriorityCheck` on a server booted as the binary boots: no forces until a player is within 30 m.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_kayak_left_alone_is_paddled() {
    paddles(320);
}
