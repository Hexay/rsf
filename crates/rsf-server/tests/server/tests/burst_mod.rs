//! `BaseProjectile.ToggleFireMode` on a gun that only a fitted mod makes burst eligible.

use super::damage_fixture::player;
use super::gun_mods::{GUN, LIGHT, SCOPE, harness, move_item};
use super::metabolism_fixture::{give, rpc};
use crate::entity::held::Held;
use crate::entity::inventory::{PlayerInventory, update_active_item};
use crate::entity::{NetId, NetIndex};
use crate::guns::TOGGLE_FIRE_MODE;

/// `Flags.Reserved6`.
const BURST_TOGGLE: i32 = 0x4000;

/// Whether the fire mode switches with `item` in the gun (the test scope has a burst count of 3).
fn switches_with(item: i32) -> bool {
    let mut h = harness();
    let (gun, held) = give(&mut h, 1, GUN, 1);
    let me = player(&h, 1);
    let contents = h.sim.world().get::<PlayerInventory>(me).unwrap().containers.item(gun).unwrap().contents.as_ref().unwrap().uid;
    update_active_item(h.sim.world_mut(), me, gun);
    let (uid, _) = give(&mut h, 1, item, 1);
    move_item(&mut h, uid, contents, -1);
    h.send(1, rpc(held, TOGGLE_FIRE_MODE, vec![]));
    let w = h.sim.world();
    let e = w.resource::<NetIndex>().0[&NetId(held)];
    w.get::<Held>(e).unwrap().flags & BURST_TOGGLE != 0
}

#[test]
fn a_burst_mod_lets_the_fire_mode_switch() {
    assert!(switches_with(SCOPE));
    assert!(!switches_with(LIGHT));
}
