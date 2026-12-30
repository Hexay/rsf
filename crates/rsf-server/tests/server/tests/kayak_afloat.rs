//! A player paddling a kayak off the 1000 map: a paddle moved to the belt and drawn, the mount RPC and button ticks.

use rsf_vehicle::input::button::{LEFT, RIGHT};

use super::boat_afloat::{Skipper, alongside, flat, turned};
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::BELT;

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

/// `Kayak.LowPriorityCheck` on a server booted as the binary boots: no forces until a player is within 30 m.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_kayak_left_alone_is_paddled() {
    paddles(320);
}
